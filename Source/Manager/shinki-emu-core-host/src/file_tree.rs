//! Read-only, session-scoped capability for seekable files and provider directories.
use shinki_emu_abi as abi;
use std::{
    ffi::c_void,
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
    sync::Mutex,
};

/// Wire-compatible with CoreKit's optional ProbeTreeV1. The locked v4 ABI
/// already exports FileTreeV1 but predates this additive probe table.
/// The tree is borrowed only for the duration of probe.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct ProbeTreeV1 {
    pub header: abi::Header,
    pub probe: Option<
        unsafe extern "C" fn(
            *const abi::FileTreeV1,
            *mut abi::ProbeResult,
            *mut abi::Error,
        ) -> abi::Status,
    >,
}
pub(crate) const PROBE_TREE: &[u8] = b"shinki.emu.probe_tree";

/// The key is opaque to the host. Only names and lengths cross the ABI.
pub struct TreeEntry {
    pub key: String,
    pub name: String,
    pub directory: bool,
    pub size: Option<u64>,
}

pub trait TreeProvider: Send {
    fn children(&self, key: &str) -> io::Result<Vec<TreeEntry>>;
    fn open(&self, key: &str) -> io::Result<File>;
}

struct Directory {
    root: String,
    provider: Box<dyn TreeProvider>,
    lists: std::collections::BTreeMap<String, Vec<TreeEntry>>,
    files: std::collections::VecDeque<(String, File, u64)>,
    count: usize,
}

fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 1024
        && !s.contains(['/', '\\', ':', '\0'])
        && !matches!(s, "." | "..")
}

impl Directory {
    fn list(&mut self, path: &str) -> io::Result<&[TreeEntry]> {
        if !self.lists.contains_key(path) {
            if path.len() > 4096 || path.matches('/').count() > 63 {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            let key = if path.is_empty() {
                self.root.clone()
            } else {
                let node = self.lookup(path)?;
                if !node.directory {
                    return Err(io::ErrorKind::NotFound.into());
                }
                node.key.clone()
            };
            let mut rows = self.provider.children(&key)?;
            if rows.len() > 4096
                || self.count + rows.len() > 131072
                || rows.iter().any(|r| !valid_name(&r.name))
            {
                return Err(io::ErrorKind::InvalidData.into());
            }
            rows.sort_by(|a, b| a.name.cmp(&b.name));
            if rows.windows(2).any(|p| p[0].name == p[1].name) {
                return Err(io::ErrorKind::InvalidData.into());
            }
            self.count += rows.len();
            self.lists.insert(path.to_owned(), rows);
        }
        Ok(&self.lists[path])
    }
    fn lookup(&mut self, path: &str) -> io::Result<&TreeEntry> {
        if path.len() > 4096 || !path.split('/').all(valid_name) {
            return Err(io::ErrorKind::NotFound.into());
        }
        let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
        let rows = self.list(dir)?;
        let index = rows
            .binary_search_by(|e| e.name.as_str().cmp(name))
            .map_err(|_| io::ErrorKind::NotFound)?;
        Ok(&rows[index])
    }
    fn file(&mut self, path: &str) -> io::Result<(&mut File, u64)> {
        let cached = self.files.iter().position(|(p, _, _)| p == path);
        let handle = if let Some(i) = cached {
            self.files.remove(i).unwrap()
        } else {
            let node = self.lookup(path)?;
            if node.directory {
                return Err(io::ErrorKind::NotFound.into());
            }
            let (key, size) = (node.key.clone(), node.size);
            let mut file = self.provider.open(&key)?;
            let len = file.seek(SeekFrom::End(0))?;
            if size.is_some_and(|size| size != len) {
                return Err(io::ErrorKind::InvalidData.into());
            }
            (path.to_owned(), file, len)
        };
        self.files.push_front(handle);
        self.files.truncate(16);
        let (_, file, len) = self.files.front_mut().unwrap();
        Ok((file, *len))
    }
}

enum Source {
    Single(File, u64),
    Directory(Directory),
}

pub struct NativeFileTree {
    source: Mutex<Source>,
    name: String,
    pub(crate) data: String,
}

impl NativeFileTree {
    pub fn single(name: String, mut file: File, data: &Path) -> io::Result<Box<Self>> {
        if !valid_name(&name) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let len = file.seek(SeekFrom::End(0))?;
        file.rewind()?;
        Self::new(name, Source::Single(file, len), data)
    }
    pub fn directory(
        root: String,
        provider: impl TreeProvider + 'static,
        data: &Path,
    ) -> io::Result<Box<Self>> {
        Self::new(
            ".".into(),
            Source::Directory(Directory {
                root,
                provider: Box::new(provider),
                lists: Default::default(),
                files: Default::default(),
                count: 0,
            }),
            data,
        )
    }
    fn new(name: String, source: Source, data: &Path) -> io::Result<Box<Self>> {
        if !data.is_absolute() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let data = data.to_str().ok_or(io::ErrorKind::InvalidInput)?.to_owned();
        Ok(Box::new(Self {
            source: Mutex::new(source),
            name,
            data,
        }))
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub(crate) fn table(&self) -> abi::FileTreeV1 {
        abi::FileTreeV1 {
            header: abi::Header {
                version: 1,
                ..abi::Header::of::<abi::FileTreeV1>()
            },
            context: std::ptr::from_ref(self).cast_mut().cast(),
            entry: Some(entry),
            read_at: Some(read_at),
            write: None,
            remove: None,
            rename: None,
            mkdir: None,
            flush: None,
        }
    }
}

// SAFETY: the host keeps the boxed context alive until probe returns or close
// has joined all core workers. Caller supplies writable ABI output spans.
unsafe extern "C" fn entry(
    ctx: *mut c_void,
    dir: abi::Bytes,
    index: u32,
    out: *mut u8,
    cap: usize,
    used: *mut usize,
    len: *mut u64,
    kind: *mut u32,
) -> abi::Status {
    if ctx.is_null() || used.is_null() || len.is_null() || kind.is_null() {
        return abi::INVALID_ARGUMENT;
    }
    let tree = unsafe { &*ctx.cast::<NativeFileTree>() };
    let Ok(path) = (unsafe { dir.text(4096) }) else {
        return abi::INVALID_ARGUMENT;
    };
    callback(|| {
        let mut source = tree.source.lock().map_err(|_| io::ErrorKind::Other)?;
        let (name, size, directory) = match &mut *source {
            Source::Single(_, len) if path.is_empty() && index == 0 => {
                (tree.name.clone(), *len, false)
            }
            Source::Single(..) => return Ok(abi::NO_MATCH),
            Source::Directory(inner) => {
                if !path.is_empty() && !path.split('/').all(valid_name) {
                    return Ok(abi::NO_MATCH);
                }
                let Some(row) = inner.list(path)?.get(index as usize) else {
                    return Ok(abi::NO_MATCH);
                };
                let (name, dir, size) = (row.name.clone(), row.directory, row.size);
                let actual = match (dir, size) {
                    (true, _) => 0,
                    (_, Some(n)) => n,
                    _ => {
                        let file = if path.is_empty() {
                            name.clone()
                        } else {
                            format!("{path}/{name}")
                        };
                        inner.file(&file)?.1
                    }
                };
                (name, actual, dir)
            }
        };
        unsafe {
            *used = name.len();
            *len = size;
            *kind = if directory { 2 } else { 1 }
        }
        if cap < name.len() {
            return Ok(abi::CAPACITY);
        }
        if out.is_null() {
            return Ok(abi::INVALID_ARGUMENT);
        }
        unsafe { std::ptr::copy_nonoverlapping(name.as_ptr(), out, name.len()) }
        Ok(abi::OK)
    })
}

fn callback(f: impl FnOnce() -> io::Result<abi::Status>) -> abi::Status {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(Ok(status)) => status,
        Ok(Err(e)) if e.kind() == io::ErrorKind::NotFound => abi::NO_MATCH,
        Ok(Err(_)) => abi::CORE_ERROR,
        Err(_) => abi::PANICKED,
    }
}

unsafe extern "C" fn read_at(
    ctx: *mut c_void,
    path: abi::Bytes,
    offset: u64,
    out: *mut u8,
    cap: usize,
    used: *mut usize,
) -> abi::Status {
    if ctx.is_null() || used.is_null() || (cap != 0 && out.is_null()) {
        return abi::INVALID_ARGUMENT;
    }
    unsafe { *used = 0 };
    let tree = unsafe { &*ctx.cast::<NativeFileTree>() };
    let Ok(path) = (unsafe { path.text(4096) }) else {
        return abi::INVALID_ARGUMENT;
    };
    callback(|| {
        let mut source = tree.source.lock().map_err(|_| io::ErrorKind::Other)?;
        let (file, len) = match &mut *source {
            Source::Single(file, len) if path == tree.name => (file, *len),
            Source::Single(..) => return Ok(abi::NO_MATCH),
            Source::Directory(inner) => inner.file(path)?,
        };
        let n = len.saturating_sub(offset).min(cap as u64).min(1024 * 1024) as usize;
        if n == 0 {
            return Ok(abi::OK);
        }
        file.seek(SeekFrom::Start(offset))?;
        let got = file.read(unsafe { std::slice::from_raw_parts_mut(out, n) })?;
        if got == 0 {
            return Ok(abi::CORE_ERROR);
        }
        unsafe { *used = got }
        Ok(abi::OK)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn directory_resolves_only_enumerated_keys_and_opens_lazily() {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };
        struct Provider(Arc<AtomicUsize>);
        impl TreeProvider for Provider {
            fn children(&self, key: &str) -> io::Result<Vec<TreeEntry>> {
                let (name, id, dir) = match key {
                    "opaque:100" => ("sub", "opaque:200", true),
                    "opaque:200" => ("A.bin", "opaque:300", false),
                    _ => panic!("provider received a path instead of a key"),
                };
                Ok(vec![TreeEntry {
                    key: id.into(),
                    name: name.into(),
                    directory: dir,
                    size: Some(3),
                }])
            }
            fn open(&self, key: &str) -> io::Result<File> {
                assert_eq!(key, "opaque:300");
                self.0.fetch_add(1, Ordering::Relaxed);
                let mut f = tempfile::tempfile()?;
                std::io::Write::write_all(&mut f, b"abc")?;
                Ok(f)
            }
        }
        let calls = Arc::new(AtomicUsize::new(0));
        let data = tempfile::tempdir().unwrap();
        let tree =
            NativeFileTree::directory("opaque:100".into(), Provider(calls.clone()), data.path())
                .unwrap();
        let table = tree.table();
        let mut buf = [0; 8];
        let (mut n, mut len, mut kind) = (0, 0, 0);
        unsafe {
            for (dir, expected, ty) in [("", "sub", 2), ("sub", "A.bin", 1)] {
                assert_eq!(
                    table.entry.unwrap()(
                        table.context,
                        abi::Bytes::new(dir.as_bytes()),
                        0,
                        buf.as_mut_ptr(),
                        8,
                        &mut n,
                        &mut len,
                        &mut kind
                    ),
                    abi::OK
                );
                assert_eq!(&buf[..n], expected.as_bytes());
                assert_eq!(kind, ty);
            }
            assert_eq!(calls.load(Ordering::Relaxed), 0);
            for bad in [
                "../A.bin",
                "sub//A.bin",
                "sub/../A.bin",
                "sub\\A.bin",
                "/sub/A.bin",
                "sub/other",
            ] {
                assert_eq!(
                    table.read_at.unwrap()(
                        table.context,
                        abi::Bytes::new(bad.as_bytes()),
                        0,
                        buf.as_mut_ptr(),
                        8,
                        &mut n
                    ),
                    abi::NO_MATCH
                );
            }
            for offset in [2, 0, 1] {
                assert_eq!(
                    table.read_at.unwrap()(
                        table.context,
                        abi::Bytes::new(b"sub/A.bin"),
                        offset,
                        buf.as_mut_ptr(),
                        8,
                        &mut n
                    ),
                    abi::OK
                );
                assert_eq!(&buf[..n], &b"abc"[offset as usize..]);
            }
        }
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn grant_is_confined_seekable_and_read_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("image");
        std::fs::write(&path, b"abcdef").unwrap();
        let grant =
            NativeFileTree::single("game.iso".into(), File::open(path).unwrap(), dir.path())
                .unwrap();
        let t = grant.table();
        assert_eq!(t.header.version, 1);
        assert!(t.write.is_none() && t.remove.is_none());
        let (mut n, mut size, mut kind) = (0, 0, 0);
        let mut b = [0; 8];
        unsafe {
            let entry = t.entry.unwrap();
            assert_eq!(
                entry(
                    t.context,
                    abi::Bytes::EMPTY,
                    0,
                    b.as_mut_ptr(),
                    1,
                    &mut n,
                    &mut size,
                    &mut kind
                ),
                abi::CAPACITY
            );
            assert_eq!((n, size, kind), (8, 6, 1));
            assert_eq!(
                entry(
                    t.context,
                    abi::Bytes::EMPTY,
                    0,
                    b.as_mut_ptr(),
                    8,
                    &mut n,
                    &mut size,
                    &mut kind
                ),
                abi::OK
            );
            assert_eq!(&b, b"game.iso");
            let read = t.read_at.unwrap();
            let path = abi::Bytes::new(b"game.iso");
            assert_eq!(read(t.context, path, 4, b.as_mut_ptr(), 8, &mut n), abi::OK);
            assert_eq!(&b[..n], b"ef");
            assert_eq!(read(t.context, path, 1, b.as_mut_ptr(), 2, &mut n), abi::OK);
            assert_eq!(&b[..n], b"bc");
            assert_eq!(read(t.context, path, 6, b.as_mut_ptr(), 2, &mut n), abi::OK);
            assert_eq!(n, 0);
            assert_eq!(
                read(
                    t.context,
                    abi::Bytes::new(b"../game.iso"),
                    0,
                    b.as_mut_ptr(),
                    2,
                    &mut n
                ),
                abi::NO_MATCH
            );
        }
    }
}
