//! Resource browser exports are scoped to a user-selected directory.
use cap_fs_ext::DirExt;
use cap_std::fs::{Dir, OpenOptions};
pub use shinki_emu_core_host::AudioPreview;
use std::{
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

pub fn pick_output(done: crate::platform::PickDone) {
    #[cfg(target_os = "android")]
    crate::platform::android::pick_export_folder(done);
    #[cfg(not(target_os = "android"))]
    crate::platform::pick_folder(shinki_emu_manager_ui_slint::tr!("选择导出目录"), done);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Conflict {
    #[default]
    Rename,
    Skip,
    Overwrite,
}

pub struct Exporter {
    destination: Destination,
    game: PathBuf,
    policy: Conflict,
    buffer: Vec<u8>,
}

enum Destination {
    Directory(PathBuf, Dir),
    #[cfg(target_os = "android")]
    DocumentTree(PathBuf),
}

fn invalid() -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, "Invalid export path")
}

// Archive entry names are virtual. Do not interpret absolute paths, alternate
// separators, drive letters or device names as host filesystem instructions.
fn safe_parts(relative: &str) -> io::Result<Vec<String>> {
    if relative.is_empty()
        || relative.len() > 4096
        || relative.contains(['\\', '\0'])
        || relative.as_bytes().get(1) == Some(&b':') && relative.as_bytes()[0].is_ascii_alphabetic()
    {
        return Err(invalid());
    }
    relative
        .split('/')
        .map(|name| {
            let name = name.trim_end_matches([' ', '.']);
            if name.is_empty() {
                return Err(invalid());
            }
            let mut clean = name.replace(|c: char| c.is_control() || "<>:\"|?*".contains(c), "_");
            let stem = clean
                .split('.')
                .next()
                .unwrap_or("")
                .trim_end()
                .to_ascii_uppercase();
            if matches!(
                stem.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            ) || ["COM", "LPT"].iter().any(|prefix| {
                stem.strip_prefix(prefix)
                    .is_some_and(|s| s.chars().count() == 1 && "0123456789¹²³".contains(s))
            }) {
                clean.insert(0, '_');
            }
            Ok(clean)
        })
        .collect()
}

fn check_cancel(cancel: &AtomicBool) -> io::Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(io::Error::new(ErrorKind::Interrupted, "Export cancelled"))
    } else {
        Ok(())
    }
}

fn stream(
    writer: &mut impl Write,
    buffer: &mut [u8],
    cancel: &AtomicBool,
    mut read: impl FnMut(u64, &mut [u8]) -> io::Result<usize>,
) -> io::Result<()> {
    let mut offset = 0u64;
    loop {
        check_cancel(cancel)?;
        let count = read(offset, buffer)?;
        check_cancel(cancel)?;
        if count == 0 {
            return writer.flush();
        }
        writer.write_all(
            buffer
                .get(..count)
                .ok_or_else(|| io::Error::from(ErrorKind::InvalidData))?,
        )?;
        offset = offset
            .checked_add(count as u64)
            .ok_or(ErrorKind::InvalidData)?;
    }
}

fn protect(path: &Path, game: &Path) -> io::Result<()> {
    if path.starts_with(game) {
        return Err(io::Error::new(
            ErrorKind::PermissionDenied,
            "Cannot export into the game directory",
        ));
    }
    Ok(())
}

impl Exporter {
    pub fn new(root: &Path, game: &Path, policy: Conflict) -> io::Result<Self> {
        #[cfg(target_os = "android")]
        if crate::platform::android_tree::is_library_uri(&root.to_string_lossy()) {
            return Ok(Self {
                destination: Destination::DocumentTree(root.into()),
                game: game.into(),
                policy,
                buffer: vec![0; 256 * 1024],
            });
        }
        let root = root.canonicalize()?;
        let game = game.canonicalize()?;
        let game = if game.is_file() {
            game.parent().ok_or_else(invalid)?.to_owned()
        } else {
            game
        };
        protect(&root, &game)?;
        // Retain the chosen directory capability across the whole batch.
        let dir = Dir::open_ambient_dir(&root, cap_std::ambient_authority())?;
        Ok(Self {
            destination: Destination::Directory(root, dir),
            game,
            policy,
            buffer: vec![0; 256 * 1024],
        })
    }

    /// False means skipped. The caller owns the per-batch progress counters.
    pub fn write(
        &mut self,
        relative: &str,
        cancel: &AtomicBool,
        read: impl FnMut(u64, &mut [u8]) -> io::Result<usize>,
    ) -> io::Result<bool> {
        check_cancel(cancel)?;
        let parts = safe_parts(relative)?;
        let (mut path, mut dir) = match &self.destination {
            Destination::Directory(root, dir) => (root.clone(), dir.try_clone()?),
            #[cfg(target_os = "android")]
            Destination::DocumentTree(root) => {
                return crate::platform::android_export::write(
                    root,
                    &self.game,
                    &parts.join("/"),
                    self.policy,
                    |file| stream(file, &mut self.buffer, cancel, read),
                );
            }
        };
        let (name, parents) = parts.split_last().ok_or_else(invalid)?;
        for parent in parents {
            path.push(parent);
            protect(&path, &self.game)?;
            match dir.create_dir(parent) {
                Err(e) if e.kind() == ErrorKind::AlreadyExists => (),
                other => other?,
            }
            dir = dir.open_dir_nofollow(parent)?;
            protect(&path.canonicalize()?, &self.game)?;
        }

        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        let mut candidate = name.clone();
        let mut number = 1;
        let (mut file, replace) = loop {
            check_cancel(cancel)?;
            match dir.open_with(&candidate, &options) {
                Ok(f) => break (f, false),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => match self.policy {
                    Conflict::Skip => return Ok(false),
                    Conflict::Rename => {
                        let path = Path::new(name);
                        let stem = path.file_stem().ok_or_else(invalid)?.to_string_lossy();
                        let ext = path
                            .extension()
                            .map(|e| format!(".{}", e.to_string_lossy()))
                            .unwrap_or_default();
                        candidate = format!("{stem} ({number}){ext}");
                        number += 1;
                    }
                    Conflict::Overwrite => {
                        if !dir.symlink_metadata(name)?.is_file() {
                            return Err(invalid());
                        }
                        // Never truncate an existing file. Commit a completed sibling
                        // so cancellation, I/O errors and hard links preserve the original.
                        static NEXT: std::sync::atomic::AtomicU64 =
                            std::sync::atomic::AtomicU64::new(1);
                        candidate = format!(
                            ".shinki-{}-{}.part",
                            std::process::id(),
                            NEXT.fetch_add(1, Ordering::Relaxed)
                        );
                        break (dir.open_with(&candidate, &options)?, true);
                    }
                },
                Err(e) => return Err(e),
            }
        };
        let result = stream(&mut file, &mut self.buffer, cancel, read);
        drop(file);
        let result = result.and_then(|_| {
            if replace {
                dir.rename(&candidate, &dir, name)
            } else {
                Ok(())
            }
        });
        if result.is_err() {
            let _ = dir.remove_file(&candidate);
        }
        result.map(|_| true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn export(out: &mut Exporter, path: &str, bytes: &[u8]) -> io::Result<bool> {
        let active = AtomicBool::new(false);
        out.write(path, &active, |offset, dst| {
            let remaining = &bytes[offset as usize..];
            let n = remaining.len().min(dst.len()).min(3);
            dst[..n].copy_from_slice(&remaining[..n]);
            Ok(n)
        })
    }
    #[test]
    fn nested_stream_preserves_files_and_can_replace_on_request() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let game = root.join("game");
        fs::create_dir(&game).unwrap();
        let mut out = Exporter::new(root, &game, Conflict::Rename).unwrap();
        assert!(export(&mut out, "a/clip.wav", b"original").unwrap());
        assert!(export(&mut out, "a/clip.wav", b"second").unwrap());
        assert_eq!(fs::read(root.join("a/clip (1).wav")).unwrap(), b"second");
        out.policy = Conflict::Skip;
        assert!(!export(&mut out, "a/clip.wav", b"ignore").unwrap());
        assert_eq!(fs::read(root.join("a/clip.wav")).unwrap(), b"original");
        out.policy = Conflict::Overwrite;
        assert!(export(&mut out, "a/clip.wav", b"new").unwrap());
        assert_eq!(fs::read(root.join("a/clip.wav")).unwrap(), b"new");
        assert!(export(&mut out, "a/empty", b"").unwrap());
        assert_eq!(fs::metadata(root.join("a/empty")).unwrap().len(), 0);
    }

    #[test]
    fn no_partial_output_or_lost_original_after_cancel_and_read_failure() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let game = root.join("game");
        fs::create_dir(&game).unwrap();
        let mut out = Exporter::new(root, &game, Conflict::Overwrite).unwrap();
        export(&mut out, "clip", b"previous").unwrap();
        let cancel = AtomicBool::new(false);
        for path in ["clip", "other"] {
            cancel.store(false, Ordering::Release);
            let result = out.write(path, &cancel, |offset, _| {
                if offset > 0 {
                    cancel.store(true, Ordering::Release);
                }
                Ok(1)
            });
            assert_eq!(result.unwrap_err().kind(), ErrorKind::Interrupted);
            cancel.store(false, Ordering::Release);
            assert!(
                out.write(path, &cancel, |_, _| Err(io::Error::other("failed")))
                    .is_err()
            );
            assert!(
                out.write(path, &cancel, |_, dst| Ok(dst.len() + 1))
                    .is_err()
            );
        }
        assert_eq!(fs::read(root.join("clip")).unwrap(), b"previous");
        assert_eq!(fs::read_dir(root).unwrap().count(), 2);
    }

    #[test]
    fn reject_unsafe_entries_and_protect_the_game_from_parent_exports() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let game = root.join("game");
        fs::create_dir(&game).unwrap();
        assert!(Exporter::new(&game, &game, Conflict::Rename).is_err());
        let mut out = Exporter::new(root, &game, Conflict::Overwrite).unwrap();
        for path in [
            "../outside",
            "nested/../a",
            "/abs",
            "a//b",
            "C:/x",
            "a\\b",
            "game/clip",
            "game./clip",
        ] {
            assert!(export(&mut out, path, b"bad").is_err(), "{path}");
        }
        assert!(export(&mut out, "con/a?.png", b"ok").unwrap());
        assert_eq!(fs::read(root.join("_con/a_.png")).unwrap(), b"ok");
        assert_eq!(fs::read_dir(game).unwrap().count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn directory_and_leaf_symlinks_are_not_followed() {
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let game = root.join("game");
        fs::create_dir(&game).unwrap();
        fs::write(game.join("file"), b"original").unwrap();
        symlink(&game, root.join("alias")).unwrap();
        symlink(game.join("file"), root.join("file")).unwrap();
        let mut out = Exporter::new(root, &game, Conflict::Overwrite).unwrap();
        assert!(export(&mut out, "alias/file", b"bad").is_err());
        assert!(export(&mut out, "file", b"bad").is_err());
        assert_eq!(fs::read(game.join("file")).unwrap(), b"original");
    }
}
