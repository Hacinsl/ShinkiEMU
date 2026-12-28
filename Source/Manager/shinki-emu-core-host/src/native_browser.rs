use super::{LoadedFamilyPlugin, NativeModule, abi};
use shinki_emu_sdk::vfs::Browser;
pub use shinki_emu_sdk::vfs::{Entry, Format};
use std::{io, path::Path, rc::Rc};

/// A worker-local reader. Drop the reader before releasing module resources.
pub struct BrowserSession {
    reader: Browser,
    _grant: Option<Box<crate::NativeFileTree>>,
    _module: Rc<NativeModule>,
}

impl LoadedFamilyPlugin {
    fn browser_table(&self) -> io::Result<abi::VfsV1> {
        if self.inner.closed {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        // SAFETY: this extension name and header identify the VFS v1 table.
        let table = unsafe {
            self.inner
                .api
                .table::<abi::VfsV1>(abi::VFS_EXTENSION, abi::VfsV1::HEADER)
        }
        .map_err(|_| io::Error::other("SHINKI_EMU_VFS_ABI"))?
        .ok_or_else(|| io::Error::new(io::ErrorKind::Unsupported, "SHINKI_EMU_VFS_UNSUPPORTED"))?;
        if !table.valid() {
            return Err(io::Error::other("SHINKI_EMU_VFS_ABI"));
        }
        Ok(table)
    }

    pub(crate) fn browse_tree(
        &self,
        tree: Box<crate::NativeFileTree>,
    ) -> io::Result<BrowserSession> {
        let table = self.browser_table()?;
        if table.open_tree.is_none() {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let grant = tree.table();
        // SAFETY: Browser copies the table and its boxed context outlives the reader.
        let reader = unsafe { Browser::open_tree(table, &grant) }?;
        Ok(BrowserSession {
            reader,
            _grant: Some(tree),
            _module: self.inner.clone(),
        })
    }

    pub(crate) fn browse(&self, path: &Path) -> io::Result<BrowserSession> {
        let table = self.browser_table()?;
        // SAFETY: the validated module is retained for the entire reader lifetime.
        let reader = unsafe { Browser::open(table, path) }?;
        Ok(BrowserSession {
            reader,
            _grant: None,
            _module: self.inner.clone(),
        })
    }
}

impl BrowserSession {
    pub fn entries(&self) -> io::Result<Vec<Entry>> {
        self.reader.entries()
    }
    pub fn visit_pages(
        &self,
        page_size: usize,
        visit: impl FnMut(&[Entry]) -> io::Result<()>,
    ) -> io::Result<()> {
        self.reader.visit_pages(page_size, visit)
    }
    pub fn read(&self, id: u64, format: Format, offset: u64, dst: &mut [u8]) -> io::Result<usize> {
        self.reader.read(id, format, offset, dst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        FamilyProviderRegistry,
        test_native::{self, Fixture},
    };
    use shinki_emu_sdk::vfs::{IndexedVfs, ReadOnlyVfs};

    fn mount(_: &Path) -> io::Result<Box<dyn ReadOnlyVfs>> {
        let entry = Entry {
            id: 73,
            path: "archive/sample/test.txt".into(),
            size: 5,
            formats: vec![Format::Utf8],
        };
        Ok(Box::new(IndexedVfs::new(vec![entry], |id, _| {
            assert_eq!(id, 73);
            Ok(b"hello".to_vec())
        })))
    }

    static TABLE: abi::VfsV1 = shinki_emu_sdk::vfs_table!(mount);

    #[test]
    fn native_browser_retains_native_module_without_game_open() {
        let mut fixture = Fixture::new("vfs-test", "fixture", "fixture");
        fixture.vfs = Some(&TABLE);
        fixture.module_owner = true;
        let calls = fixture.calls.clone();
        let mut registry = FamilyProviderRegistry::new();
        registry
            .register_provider(test_native::install(0, fixture))
            .unwrap();
        let reader = registry.browse("vfs-test", Path::new(".")).unwrap();
        drop(registry);
        let entries = reader.entries().unwrap();
        assert_eq!(entries[0].path, "archive/sample/test.txt");
        assert_eq!(entries[0].formats, [Format::Utf8]);
        let mut chunk = [0; 3];
        assert_eq!(reader.read(73, Format::Raw, 2, &mut chunk).unwrap(), 3);
        assert_eq!(&chunk, b"llo");
        assert_eq!(reader.read(73, Format::Utf8, 5, &mut chunk).unwrap(), 0);
        assert!(
            !calls
                .lock()
                .iter()
                .any(|call| matches!(call.name, "open" | "module_destroy"))
        );
        drop(reader);
        assert!(
            calls
                .lock()
                .iter()
                .any(|call| call.name == "module_destroy")
        );
    }

    #[test]
    fn native_browser_optional_extension_checked_only_on_demand() {
        static INVALID: abi::VfsV1 = abi::VfsV1 {
            read: None,
            ..TABLE
        };
        for (table, expected) in [
            (None, io::ErrorKind::Unsupported),
            (Some(&INVALID), io::ErrorKind::Other),
        ] {
            let mut fixture = Fixture::new("vfs-test", "fixture", "fixture");
            fixture.vfs = table;
            let mut plugin = test_native::install(0, fixture);
            assert_eq!(
                plugin.browse(Path::new(".")).err().unwrap().kind(),
                expected
            );
            plugin.shutdown().unwrap();
        }
    }

    #[test]
    fn native_browser_grant_survives_registry_and_can_cancel_listing() {
        fn tree_mount(tree: abi::FileTreeV1) -> io::Result<Box<dyn ReadOnlyVfs>> {
            // SAFETY: the host owns the grant for the full reader lifetime.
            Ok(Box::new(unsafe {
                shinki_emu_sdk::vfs::FileTreeVfs::new(tree)
            }?))
        }
        static TREE: abi::VfsV1 = shinki_emu_sdk::vfs_table!(mount, tree_mount);
        let mut fixture = Fixture::new("vfs-test", "fixture", "fixture");
        fixture.vfs = Some(&TREE);
        let mut registry = FamilyProviderRegistry::new();
        registry
            .register_provider(test_native::install(0, fixture))
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.bin");
        std::fs::write(&path, b"content").unwrap();
        let tree = crate::NativeFileTree::single(
            "data.bin".into(),
            std::fs::File::open(&path).unwrap(),
            dir.path(),
        )
        .unwrap();
        let reader = registry.browse_tree("vfs-test", tree).unwrap();
        drop(registry);
        let error = reader
            .visit_pages(1, |_| Err(io::ErrorKind::Interrupted.into()))
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
        let entries = reader.entries().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].path, "data.bin");
        let mut buf = [0; 4];
        assert_eq!(
            reader
                .read(entries[0].id, Format::Raw, 3, &mut buf)
                .unwrap(),
            4
        );
        assert_eq!(&buf, b"tent");
        drop(reader);
        assert_eq!(std::fs::read(path).unwrap(), b"content");
    }

    /// Consumer-side smoke test for a locally built producer and its fixture.
    #[test]
    #[ignore = "requires SHINKI_VFS_LIBRARY, SHINKI_VFS_PLUGIN and SHINKI_VFS_FIXTURE"]
    fn native_browser_artifact() {
        let plugin = std::env::var("SHINKI_VFS_PLUGIN").unwrap();
        let path = std::env::var_os("SHINKI_VFS_LIBRARY").unwrap();
        let source = std::env::var_os("SHINKI_VFS_FIXTURE").unwrap();
        let mut registry = FamilyProviderRegistry::new();
        registry
            .register_provider(LoadedFamilyPlugin::load_for_plugin(path, &plugin).unwrap())
            .unwrap();
        let reader = registry.browse(&plugin, Path::new(&source)).unwrap();
        let files = reader.entries().unwrap();
        assert!(!files.is_empty());
        let mut buf = [0; 4096];
        let mut converted = 0;
        let previews = [Format::Png, Format::Wav, Format::Utf8]
            .into_iter()
            .filter_map(|format| files.iter().find(|e| e.formats.contains(&format)));
        for entry in files.iter().take(4).chain(previews) {
            let n = reader.read(entry.id, Format::Raw, 0, &mut buf).unwrap();
            assert!(n as u64 <= entry.size && (n != 0 || entry.size == 0));
            assert_eq!(
                reader
                    .read(entry.id, Format::Raw, entry.size, &mut buf)
                    .unwrap(),
                0
            );
            for format in &entry.formats {
                let n = reader.read(entry.id, *format, 0, &mut buf).unwrap();
                match format {
                    Format::Png => assert!(buf[..n].starts_with(b"\x89PNG\r\n\x1a\n")),
                    Format::Wav => {
                        assert!(buf[..n].starts_with(b"RIFF") && buf.get(8..12) == Some(b"WAVE"))
                    }
                    Format::Utf8 => assert!(
                        std::str::from_utf8(&buf[..n])
                            .err()
                            .is_none_or(|e| e.error_len().is_none())
                    ),
                    Format::Raw => panic!("raw format is implicit"),
                }
                converted += 1;
            }
        }
        eprintln!("{} files, {converted} preview samples", files.len());
        drop(reader);
        registry.shutdown().unwrap();
    }
}
