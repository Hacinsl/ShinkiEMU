//! Link CoreKit tests/media_fixture.cpp with the real adapter and bridge using
//! SHINKI_RETRO_HOST_AUDIO. This exercises only the adapter protocol.
use shinki_emu_core_host::{
    LoadedFamilyPlugin, NativeFileTree, NativeOpenRequest, no_host_services,
};
use shinki_emu_manager_core::{
    NativeCancellation,
    model::{FramePoll, WindowState, allocate_session_epoch},
};
use std::{
    fs::{self, File},
    path::PathBuf,
};
struct FixtureDirectory;
impl shinki_emu_core_host::TreeProvider for FixtureDirectory {
    fn children(&self, key: &str) -> std::io::Result<Vec<shinki_emu_core_host::TreeEntry>> {
        let mut rows = Vec::new();
        for entry in fs::read_dir(key)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if !kind.is_dir() && !kind.is_file() {
                continue;
            }
            rows.push(shinki_emu_core_host::TreeEntry {
                key: entry.path().to_str().unwrap().to_owned(),
                name: entry.file_name().to_str().unwrap().to_owned(),
                size: Some(entry.metadata()?.len()),
                directory: kind.is_dir(),
            })
        }
        Ok(rows)
    }
    fn open(&self, key: &str) -> std::io::Result<File> {
        File::open(key)
    }
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    let mut plugin = LoadedFamilyPlugin::load(PathBuf::from(args.next().unwrap())).unwrap();
    let path = PathBuf::from(args.next().unwrap());
    let data = tempfile::tempdir().unwrap();
    let storage = data.path().join("saves");
    let name = if path.is_dir() {
        ".".to_owned()
    } else {
        path.file_name().unwrap().to_str().unwrap().to_owned()
    };
    let grant = |name| {
        if path.is_dir() {
            NativeFileTree::directory(
                path.to_str().unwrap().to_owned(),
                FixtureDirectory,
                &storage,
            )
            .unwrap()
        } else {
            NativeFileTree::single(name, File::open(&path).unwrap(), &storage).unwrap()
        }
    };
    if path.is_file() {
        let bad = grant("wrong.txt".to_owned());
        assert!(plugin.probe_tree(&bad).unwrap().is_none());
    }
    let mode = args.next();
    if mode.as_deref() == Some(std::ffi::OsStr::new("--reject")) {
        assert!(plugin.probe_tree(&grant(name)).unwrap().is_none());
        assert!(!storage.exists());
        plugin.shutdown().unwrap();
        println!("invalid grant rejected");
        return;
    }
    if mode.as_deref() == Some(std::ffi::OsStr::new("--probe-only")) {
        let hit = plugin.probe_tree(&grant(name)).unwrap().unwrap();
        assert!(!storage.exists());
        plugin.shutdown().unwrap();
        println!("{} probe OK", hit.family_id);
        return;
    }
    assert!(
        fs::metadata(&path).unwrap().len() <= 16 * 1024 * 1024,
        "use --probe-only for full images"
    );
    let before = path.is_file().then(|| fs::read(&path).unwrap());
    for pass in 0..2 {
        let tree = grant(name.clone());
        let hit = plugin.probe_tree(&tree).unwrap().unwrap();
        if pass == 0 {
            assert!(!storage.exists());
        }
        let epoch = allocate_session_epoch().unwrap();
        let cancellation = NativeCancellation::new(epoch);
        let mut session = plugin
            .open_source(
                NativeOpenRequest {
                    null_audio: true,
                    game_path: name.clone(),
                    session_epoch: epoch,
                    configuration: vec![],
                    initial_window: WindowState {
                        width: 64,
                        height: 48,
                        scale_factor: 1.,
                        focused: true,
                        visible: true,
                        suspended: false,
                    },
                    host: no_host_services(&cancellation),
                    text_async: None,
                    caption: None,
                    view: None,
                    gpu_scene: None,
                    cancellation,
                    render_extent: None,
                },
                Some(tree),
            )
            .unwrap();
        let mut ready = false;
        for _ in 0..100 {
            if let FramePoll::Ready(_) = session.acquire_frame(None).unwrap() {
                ready = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(ready);
        session.close().unwrap();
        if let Some(bytes) = &before {
            assert_eq!(bytes, &fs::read(&path).unwrap());
        }
        println!("{} grant pass {} OK", hit.family_id, pass + 1);
    }
    plugin.shutdown().unwrap();
}
