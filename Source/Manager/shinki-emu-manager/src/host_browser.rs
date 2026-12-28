//! Standalone resource explorer. All filesystem access runs on a per-game worker.
use super::{ManagerController, Wiring};
use crate::{
    browser::{Entry, Format},
    browser_export::{AudioPreview, Conflict, pick_output},
};
use shinki_emu_manager_ui_slint::{Browser, BrowserRow, HexByte, tr};
use slint::{
    ComponentHandle, Image, Model, ModelNotify, ModelRc, ModelTracker, Rgba8Pixel,
    SharedPixelBuffer,
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashMap},
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

#[path = "host_browser_worker.rs"]
mod worker;
use worker::{Content, Event, Job, best};

#[derive(Clone)]
enum Node {
    Folder(Arc<str>),
    File(usize),
}

impl Node {
    fn path<'a>(&'a self, index: &'a Index) -> &'a str {
        match self {
            Node::Folder(path) => path,
            Node::File(id) => &index.files[*id].path,
        }
    }
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

#[derive(Default)]
struct Index {
    files: Vec<Entry>,
    children: BTreeMap<Arc<str>, Vec<Node>>,
}
impl Index {
    // Built on the browser worker. Store each file once and share directory
    // strings between the directory lookup and its parent's child list.
    fn new(files: Vec<Entry>) -> Self {
        let mut children = BTreeMap::<Arc<str>, Vec<Node>>::new();
        children.insert(Arc::from(""), vec![]);
        for (id, file) in files.iter().enumerate() {
            let mut dir = parent(&file.path);
            let mut child = Node::File(id);
            loop {
                if let Some(list) = children.get_mut(dir) {
                    list.push(child);
                    break;
                }
                let path = Arc::<str>::from(dir);
                children.insert(path.clone(), vec![child]);
                child = Node::Folder(path);
                dir = parent(dir);
            }
        }
        for list in children.values_mut() {
            list.sort_unstable_by(|a, b| match (a, b) {
                (Node::Folder(a), Node::Folder(b)) => a.cmp(b),
                (Node::File(a), Node::File(b)) => files[*a].path.cmp(&files[*b].path),
                (Node::Folder(_), _) => std::cmp::Ordering::Less,
                _ => std::cmp::Ordering::Greater,
            });
        }
        Self { files, children }
    }
}

// Only visible nodes enter the list. Slint requests labels lazily, including
// when an archive has tens of thousands of files under one directory.
struct Tree {
    index: Arc<Index>,
    visible: Vec<(Node, i32, bool)>,
    notify: ModelNotify,
}
impl Tree {
    fn new(index: Arc<Index>, expanded: &BTreeSet<String>) -> Self {
        let mut visible = Vec::new();
        let mut stack = vec![(Node::Folder(Arc::from("")), 0)];
        while let Some((node, depth)) = stack.pop() {
            let open = matches!(&node, Node::Folder(path) if expanded.contains(path.as_ref()));
            if open && let Some(children) = index.children.get(node.path(&index)) {
                stack.extend(
                    children
                        .iter()
                        .rev()
                        .map(|child| (child.clone(), depth + 1)),
                );
            }
            visible.push((node, depth, open));
        }
        Self {
            index,
            visible,
            notify: ModelNotify::default(),
        }
    }
}
impl Model for Tree {
    type Data = BrowserRow;
    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
    fn row_count(&self) -> usize {
        self.visible.len()
    }
    fn row_data(&self, i: usize) -> Option<BrowserRow> {
        let (node, depth, expanded) = self.visible.get(i)?;
        let path = node.path(&self.index);
        Some(BrowserRow {
            name: display(path).into(),
            path: path.into(),
            depth: *depth,
            expanded: *expanded,
            folder: matches!(node, Node::Folder(_)),
            ..Default::default()
        })
    }
}

fn display(path: &str) -> &str {
    match path {
        "" => tr!("根目录"),
        "logical" => tr!("逻辑文件系统"),
        "archive" => tr!("原始封包"),
        _ => path.rsplit('/').next().unwrap_or(path),
    }
}

fn size(n: u64) -> String {
    match n {
        0..1024 => format!("{n} B"),
        1024..1048576 => format!("{:.1} KiB", n as f64 / 1024.0),
        _ => format!("{:.1} MiB", n as f64 / 1048576.0),
    }
}

fn open_failure(message: &str) -> String {
    if matches!(message, "SHINKI_EMU_VFS_UNSUPPORTED" | "SHINKI_EMU_VFS_ABI") {
        return format!("{} · VFS v1 {}", tr!("文件浏览"), tr!("不可用"));
    }
    let detail = shinki_emu_manager_ui_slint::describe_error(message);
    format!("{} · {}", tr!("无法打开资源"), detail.title)
}

fn folder(path: &str) -> BrowserRow {
    BrowserRow {
        name: display(path).into(),
        path: path.into(),
        folder: true,
        ..Default::default()
    }
}

fn kind(entry: &Entry) -> &str {
    match best(entry) {
        Format::Png => "PNG",
        Format::Wav => "WAV",
        Format::Utf8 => "UTF-8",
        Format::Raw => display(&entry.path)
            .rsplit_once('.')
            .map_or("", |(_, ext)| ext),
    }
}

type Paths = Vec<(String, Option<usize>)>;

#[derive(Default)]
struct Listing {
    directory: String,
    search: String,
    recursive: bool,
    sort: String,
    reverse: bool,
}

#[derive(Default)]
struct Rows {
    index: Arc<Index>,
    paths: Paths,
    selection: RefCell<BTreeSet<usize>>,
    notify: ModelNotify,
    thumbnails: RefCell<HashMap<u64, Image>>,
    recursive: bool,
}
impl Rows {
    fn file_row(&self, path: &str) -> Option<usize> {
        self.paths
            .iter()
            .position(|(p, file)| file.is_some() && p == path)
    }

    fn file(&self, i: usize) -> Option<&Entry> {
        self.index.files.get(self.paths.get(i)?.1?)
    }
}

impl Listing {
    fn paths(&self, index: &Index) -> Paths {
        let prefix = prefix(&self.directory);
        let query = self.search.to_lowercase();
        let recursive = self.recursive && !query.is_empty();
        let mut paths = Vec::new();
        // Ordinary navigation visits just one child list. Only a recursive
        // search needs to inspect other directories.
        let mut append = |nodes: &[Node]| {
            for node in nodes {
                let path = node.path(index);
                if query.is_empty() || display(path).to_lowercase().contains(&query) {
                    let id = match node {
                        Node::Folder(_) => None,
                        Node::File(i) => Some(*i),
                    };
                    paths.push((path.to_owned(), id));
                }
            }
        };
        if let Some(nodes) = index.children.get(self.directory.as_str()) {
            append(nodes);
        }
        if recursive {
            for (key, nodes) in index.children.range(Arc::<str>::from(prefix.as_str())..) {
                if !key.starts_with(&prefix) {
                    break;
                }
                if !key.is_empty() {
                    append(nodes);
                }
            }
        } else if !self.reverse && !matches!(self.sort.as_str(), "size" | "kind") {
            return paths;
        }
        paths.sort_unstable_by(|(a, x), (b, y)| {
            x.is_some().cmp(&y.is_some()).then_with(|| {
                let order = match (*x, *y, self.sort.as_str()) {
                    (Some(i), Some(j), "size") => index.files[i].size.cmp(&index.files[j].size),
                    (Some(i), Some(j), "kind") => kind(&index.files[i]).cmp(kind(&index.files[j])),
                    _ => std::cmp::Ordering::Equal,
                }
                .then_with(|| a.cmp(b));
                if self.reverse { order.reverse() } else { order }
            })
        });
        paths
    }
}
impl Model for Rows {
    type Data = BrowserRow;
    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
    fn row_count(&self) -> usize {
        self.paths.len()
    }
    fn row_data(&self, i: usize) -> Option<BrowserRow> {
        let (path, _) = self.paths.get(i)?;
        let mut row = if let Some(entry) = self.file(i) {
            BrowserRow {
                path: path.as_str().into(),
                name: display(path).into(),
                size: size(entry.size).into(),
                kind: kind(entry).into(),
                thumb: self
                    .thumbnails
                    .borrow()
                    .get(&entry.id)
                    .cloned()
                    .unwrap_or_default(),
                ..Default::default()
            }
        } else {
            folder(path)
        };
        if self.recursive {
            row.name = path.as_str().into();
        }
        row.selected = self.selection.borrow().contains(&i);
        Some(row)
    }
}

fn prefix(path: &str) -> String {
    if path.is_empty() {
        String::new()
    } else {
        format!("{path}/")
    }
}

// Keep a single page of raw bytes. Column count belongs to each view, so
// resizing or expanding a preview never has to reread the archive.
struct HexPage {
    offset: usize,
    bytes: Vec<u8>,
    notify: ModelNotify,
}

impl Model for HexPage {
    type Data = HexByte;
    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
    fn row_count(&self) -> usize {
        self.bytes.len()
    }
    fn row_data(&self, i: usize) -> Option<HexByte> {
        let value = *self.bytes.get(i)?;
        let offset = self.offset.checked_add(i)?;
        Some(HexByte {
            offset: format!("{offset:08X}").into(),
            hex: format!("{value:02X}").into(),
            ascii: if value.is_ascii_graphic() || value == b' ' {
                char::from(value).to_string().into()
            } else {
                "·".into()
            },
        })
    }
}

struct Worker {
    jobs: mpsc::Sender<Job>,
    events: mpsc::Receiver<Event>,
    stop: Arc<AtomicBool>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
struct Explorer {
    worker: Option<Worker>,
    preview: Arc<AtomicBool>,
    export: Arc<AtomicBool>,
    thumbnails: Arc<AtomicBool>,
    pending: HashMap<u64, usize>,
    rows: Rc<Rows>,
    expanded: BTreeSet<String>,
    tree: Option<Rc<Tree>>,
    pending_file: Option<String>,
    back: Vec<String>,
    forward: Vec<String>,
    anchor: usize,
    reverse: bool,
    sort: String,
    audio: Option<AudioPreview>,
    wav: Option<Vec<u8>>,
    playing: Option<mpsc::Receiver<Result<AudioPreview, String>>>,
    text: String,
}

impl Drop for Explorer {
    fn drop(&mut self) {
        for flag in [&self.preview, &self.export, &self.thumbnails] {
            flag.store(true, Ordering::Relaxed);
        }
    }
}

fn image(pixels: image::RgbaImage) -> Image {
    Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
        pixels.as_raw(),
        pixels.width(),
        pixels.height(),
    ))
}

impl Explorer {
    fn reset(&mut self, b: &Browser) {
        *self = Self::default();
        b.set_rows(ModelRc::default());
        b.set_tree(ModelRc::default());
        b.set_tree_current(-1);
        b.set_tree_depth(0);
        b.set_crumbs(ModelRc::default());
        b.set_previous(false);
        b.set_next(false);
        b.set_multi(false);
        b.set_conflict(0);
        b.set_path("".into());
        b.set_query("".into());
        b.set_pane("".into());
        b.set_status("".into());
        b.set_exporting(false);
        b.set_busy(false);
        b.set_title("".into());
        self.clear(b);
    }
    fn open<C: ManagerController>(&mut self, b: &Browser, w: &Wiring<C>) {
        self.reset(b);
        let id = b.get_game_id();
        if id.is_empty() {
            b.set_pane("games".into());
            return;
        }
        let Some(game) = b.get_games().iter().find(|game| game.path == id) else {
            b.set_game_id("".into());
            b.set_pane("games".into());
            return;
        };
        b.set_title(game.name);
        let source = match w.controller.borrow().browser_source(&id) {
            Ok(source) => source,
            Err(e) => {
                b.set_status(open_failure(&e).into());
                return;
            }
        };
        let (tx, jobs) = mpsc::channel();
        let (out, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        match std::thread::Builder::new()
            .name("resource-browser".into())
            .stack_size(8 * 1024 * 1024)
            .spawn(move || worker::run(source, jobs, out, stopped))
        {
            Ok(_) => {
                self.worker = Some(Worker {
                    jobs: tx,
                    events: rx,
                    stop,
                });
                b.set_busy(true);
                b.set_status(tr!("正在读取资源目录…").into());
            }
            Err(e) => b.set_status(e.to_string().into()),
        }
    }
    fn clear(&mut self, b: &Browser) {
        self.rows.selection.borrow_mut().clear();
        self.rows.notify.reset();
        b.set_selected(0);
        b.set_current(-1);
        b.set_selected_path("".into());
        b.set_filename("".into());
        b.set_metadata("".into());
        self.clear_preview(b);
    }
    fn clear_preview(&mut self, b: &Browser) {
        self.preview.store(true, Ordering::Relaxed);
        self.audio = None;
        self.playing = None;
        self.wav = None;
        self.text.clear();
        b.set_content("".into());
        b.set_hex_data(ModelRc::default());
        b.set_text_preview(false);
        b.set_preview_encoding("".into());
        b.set_picture(Image::default());
        b.set_audio(false);
        b.set_page(0);
        b.set_more(false);
        b.set_find("".into());
        if !b.get_exporting() && !b.get_busy() {
            b.set_status("".into());
        }
    }
    fn rebuild_tree(&mut self, b: &Browser) {
        let tree = Rc::new(Tree::new(self.rows.index.clone(), &self.expanded));
        b.set_tree_depth(
            tree.visible
                .iter()
                .map(|(_, depth, _)| *depth)
                .max()
                .unwrap_or(0),
        );
        b.set_tree_current(-1);
        b.set_tree(ModelRc::from(tree.clone()));
        self.tree = Some(tree);
    }

    fn refresh(&mut self, b: &Browser) {
        self.pending_file = None;
        self.clear(b);
        self.anchor = 0;
        b.set_multi(false);
        self.thumbnails.store(true, Ordering::Relaxed);
        self.thumbnails = Arc::default();
        self.pending.clear();
        let path = b.get_path();
        let index = self.rows.index.clone();
        self.rows = Rc::new(Rows {
            index,
            ..Default::default()
        });
        b.set_rows(ModelRc::from(self.rows.clone()));
        if let Some(worker) = &self.worker {
            let listing = Listing {
                directory: path.to_string(),
                search: b.get_query().to_string(),
                recursive: b.get_recursive(),
                sort: self.sort.clone(),
                reverse: self.reverse,
            };
            let _ = worker
                .jobs
                .send(Job::List(listing, self.thumbnails.clone()));
            if !b.get_exporting() {
                b.set_status(tr!("正在读取…").into());
            }
        }
        let mut crumbs = vec![folder("")];
        if !path.is_empty() {
            crumbs.extend(path.match_indices('/').map(|(i, _)| folder(&path[..i])));
            crumbs.push(folder(&path));
        }
        b.set_crumbs(ModelRc::from(crumbs.as_slice()));
        b.set_previous(!self.back.is_empty());
        b.set_next(!self.forward.is_empty());
    }
    fn go(&mut self, b: &Browser, path: &str, record: bool) {
        let path = path.trim_matches('/');
        if !path.is_empty() && !self.rows.index.children.contains_key(path) {
            b.set_status(tr!("目录不存在").into());
            return;
        }
        let before = self.expanded.len();
        self.expanded.insert(String::new());
        self.expanded
            .extend(path.match_indices('/').map(|(i, _)| path[..i].to_owned()));
        self.expanded.insert(path.to_owned());
        if self.expanded.len() != before || self.tree.is_none() {
            self.rebuild_tree(b);
        }
        if let Some(tree) = &self.tree
            && let Some(row) = tree
                .visible
                .iter()
                .position(|(node, _, _)| matches!(node, Node::Folder(dir) if dir.as_ref() == path))
        {
            b.set_tree_current(row as i32);
        }
        self.show_directory(b, path, record);
    }

    fn show_directory(&mut self, b: &Browser, path: &str, record: bool) {
        if record && path != b.get_path().as_str() {
            self.back.push(b.get_path().to_string());
            self.forward.clear();
        }
        b.set_query("".into());
        b.set_path(path.into());
        self.refresh(b);
    }

    fn select_tree_file(&mut self, b: &Browser, path: &str) {
        // The clicked node is already visible. Rebuilding the tree or revealing
        // its parent would move the viewport away from the user's selection.
        let directory = parent(path);
        if b.get_path().as_str() == directory
            && b.get_query().is_empty()
            && let Some(row) = self.rows.file_row(path)
        {
            self.choose(b, row, false, false);
            return;
        }
        self.show_directory(b, directory, true);
        self.pending_file = Some(path.to_owned());
    }

    fn choose(&mut self, b: &Browser, i: usize, ctrl: bool, shift: bool) {
        self.clear_preview(b);
        let Some((path, _)) = self.rows.paths.get(i) else {
            return;
        };
        let mut selected = self.rows.selection.borrow_mut();
        let previous = selected.first().copied();
        let redraw = shift || (!ctrl && selected.len() > 1);
        if !ctrl {
            selected.clear();
        }
        if shift {
            selected.extend(self.anchor.min(i)..=self.anchor.max(i).min(self.rows.row_count() - 1));
        } else {
            self.anchor = i;
            if !selected.insert(i) {
                selected.remove(&i);
            }
        }
        b.set_selected(selected.len() as i32);
        let active = selected.contains(&i);
        drop(selected);
        if redraw {
            self.rows.notify.reset();
        } else {
            if !ctrl
                && let Some(old) = previous
                && old != i
            {
                self.rows.notify.row_changed(old);
            }
            self.rows.notify.row_changed(i);
        }
        b.set_current(if active { i as i32 } else { -1 });
        b.set_selected_path(if active && self.rows.file(i).is_some() {
            path.as_str().into()
        } else {
            "".into()
        });
        b.set_filename(if active {
            display(path).into()
        } else {
            "".into()
        });
        b.set_metadata(if active {
            path.as_str().into()
        } else {
            "".into()
        });
        if active && let Some(entry) = self.rows.file(i) {
            b.set_metadata(format!("{} · {}\n{}", kind(entry), size(entry.size), path).into());
            b.set_text_preview(worker::is_text(entry));
            self.preview(b, 0);
        }
    }
    fn preview(&mut self, b: &Browser, page: usize) {
        if let Some(entry) = self.rows.file(b.get_current() as usize)
            && let Some(worker) = &self.worker
        {
            self.preview.store(true, Ordering::Relaxed);
            self.preview = Arc::default();
            b.set_page(page as i32);
            if !b.get_exporting() {
                b.set_status(tr!("正在读取…").into());
            }
            let _ = worker.jobs.send(Job::Preview(
                entry.clone(),
                page,
                encoding_rs::Encoding::for_label(b.get_preview_encoding().as_bytes()),
                self.preview.clone(),
            ));
        }
    }
    fn visible(&mut self, first: usize, len: usize) {
        let Some(worker) = &self.worker else {
            return;
        };
        for i in first..(first + len).min(self.rows.row_count()) {
            let Some(file) = self.rows.file(i) else {
                continue;
            };
            if best(file) != Format::Png
                && !matches!(
                    kind(file).to_ascii_lowercase().as_str(),
                    "jpg" | "jpeg" | "png" | "bmp" | "webp"
                )
            {
                continue;
            }
            if self.pending.len() >= 4 {
                break;
            }
            if !self.rows.thumbnails.borrow().contains_key(&file.id)
                && !self.pending.contains_key(&file.id)
            {
                self.pending.insert(file.id, i);
                let _ = worker
                    .jobs
                    .send(Job::Thumbnail(file.clone(), self.thumbnails.clone()));
            }
        }
    }
    fn sound(&mut self, b: &Browser, action: &str, value: f32) {
        if action == "volume" {
            b.set_gain(value);
        }
        if let Some(player) = &self.audio {
            match action {
                "seek" => player.seek(value),
                "volume" => player.volume(value),
                _ => {
                    if player.position() >= player.duration() {
                        player.seek(0.0);
                    }
                    b.set_paused(!b.get_paused());
                    player.pause(b.get_paused());
                }
            }
        } else if action == "toggle"
            && let Some(wav) = self.wav.take()
        {
            let (sender, receiver) = mpsc::channel();
            self.playing = Some(receiver);
            std::thread::spawn(move || {
                let _ = sender.send(AudioPreview::play(wav));
            });
        }
    }
    fn poll(&mut self, b: &Browser) {
        if let Some(rx) = &self.playing
            && let Ok(result) = rx.try_recv()
        {
            self.playing = None;
            match result {
                Ok(player) => {
                    player.volume(b.get_gain());
                    b.set_paused(false);
                    b.set_duration(player.duration());
                    self.audio = Some(player);
                }
                Err(e) => b.set_status(e.into()),
            }
        }
        if let Some(player) = &self.audio {
            b.set_position(player.position());
            if player.position() >= player.duration() {
                b.set_paused(true);
            }
        }
        while let Some(worker) = &self.worker {
            let event = match worker.events.try_recv() {
                Ok(e) => e,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(_) => {
                    self.worker = None;
                    b.set_busy(false);
                    b.set_exporting(false);
                    if b.get_status().is_empty() {
                        b.set_status(tr!("无法打开资源").into());
                    }
                    break;
                }
            };
            match event {
                Event::Rows(cancel, paths, recursive) => {
                    if cancel.load(Ordering::Relaxed) {
                        continue;
                    }
                    self.rows = Rc::new(Rows {
                        index: self.rows.index.clone(),
                        paths,
                        recursive,
                        ..Default::default()
                    });
                    b.set_rows(ModelRc::from(self.rows.clone()));
                    if let Some(path) = self.pending_file.take()
                        && let Some(row) = self.rows.file_row(&path)
                    {
                        self.choose(b, row, false, false);
                    }
                    if !b.get_exporting() {
                        b.set_status("".into());
                    }
                }
                Event::Index(index) => {
                    self.rows = Rc::new(Rows {
                        index,
                        ..Default::default()
                    });
                    b.set_busy(false);
                    self.go(b, "", false);
                }
                Event::Error(e) => {
                    b.set_busy(false);
                    b.set_status(open_failure(&e).into());
                }
                Event::Progress(s) => b.set_status(s.into()),
                Event::Done(s) => {
                    b.set_exporting(false);
                    b.set_status(s.into());
                }
                Event::Thumbnail(id, pixels) => {
                    let Some(row) = self.pending.remove(&id) else {
                        continue;
                    };
                    let mut cache = self.rows.thumbnails.borrow_mut();
                    if cache.len() >= 128 {
                        cache.clear();
                    }
                    cache.insert(id, pixels.map(image).unwrap_or_default());
                    drop(cache);
                    self.rows.notify.row_changed(row);
                }
                Event::Preview(cancel, result) => {
                    if cancel.load(Ordering::Relaxed) {
                        continue;
                    }
                    if !b.get_exporting() {
                        b.set_status("".into());
                    }
                    match result {
                        Ok(Content::Bitmap(pixels)) => {
                            b.set_metadata(
                                format!(
                                    "{} × {} · {}",
                                    pixels.width(),
                                    pixels.height(),
                                    b.get_metadata()
                                )
                                .into(),
                            );
                            b.set_picture(image(pixels));
                        }
                        Ok(Content::Audio(wav)) => {
                            self.wav = Some(wav);
                            b.set_audio(true);
                            b.set_paused(true);
                            b.set_position(0.);
                            b.set_duration(0.);
                        }
                        Ok(Content::Binary {
                            offset,
                            bytes,
                            more,
                        }) => {
                            b.set_hex_wide(
                                offset.saturating_add(bytes.len().saturating_sub(1))
                                    > u32::MAX as usize,
                            );
                            b.set_hex_data(ModelRc::new(HexPage {
                                offset,
                                bytes,
                                notify: ModelNotify::default(),
                            }));
                            b.set_more(more);
                        }
                        Ok(Content::Text(text, more)) => {
                            self.text = text;
                            b.set_content(self.text.as_str().into());
                            b.set_more(more);
                        }
                        Err(e) => b.set_status(e.into()),
                    }
                }
            }
        }
    }
    fn action(&mut self, b: &Browser, action: &str) {
        match action {
            "forward" => {
                if let Some(path) = self.forward.pop() {
                    self.back.push(b.get_path().to_string());
                    self.go(b, &path, false);
                }
            }
            "back" => {
                if let Some(path) = self.back.pop() {
                    self.forward.push(b.get_path().to_string());
                    self.go(b, &path, false);
                }
            }
            "up" => self.go(
                b,
                b.get_path().rsplit_once('/').map_or("", |pair| pair.0),
                true,
            ),
            "search" => self.refresh(b),
            "clear" => {
                self.clear(b);
                b.set_multi(false);
            }
            "all" => {
                if self.rows.selection.borrow().len() == self.rows.row_count() {
                    self.clear(b);
                    b.set_multi(false);
                } else {
                    self.rows
                        .selection
                        .borrow_mut()
                        .extend(0..self.rows.row_count());
                    self.rows.notify.reset();
                    b.set_selected(self.rows.row_count() as i32);
                    b.set_multi(true);
                }
            }
            "enter" => {
                if let Some((path, file)) = self.rows.paths.get(b.get_current() as usize) {
                    if file.is_none() {
                        self.go(b, &path.clone(), true);
                    } else {
                        b.set_pane("preview".into());
                    }
                }
            }
            "encoding" => {
                self.text.clear();
                b.set_content("".into());
                b.set_find("".into());
                b.set_more(false);
                self.preview(b, 0);
            }
            "prev-page" => self.preview(b, b.get_page().saturating_sub(1).max(0) as usize),
            "next-page" => self.preview(b, b.get_page() as usize + 1),
            "name" | "size" | "kind" => {
                self.reverse = self.sort == action && !self.reverse;
                self.sort = action.to_owned();
                self.refresh(b);
            }
            "cancel" => {
                if b.get_busy() {
                    self.reset(b);
                    b.set_pane("games".into());
                } else {
                    self.export.store(true, Ordering::Relaxed);
                }
            }
            "find" => {
                let query = b.get_find();
                if query.is_empty() {
                    b.set_content(self.text.as_str().into());
                } else {
                    let lines = self
                        .text
                        .lines()
                        .filter(|line| line.contains(query.as_str()))
                        .collect::<Vec<_>>();
                    b.set_content(if lines.is_empty() {
                        tr!("未找到文本").into()
                    } else {
                        lines.join("\n").into()
                    });
                }
            }
            _ => {}
        }
    }
    fn export(&mut self, b: &Browser, output: PathBuf, convert: bool) {
        if b.get_exporting() || b.get_selected() == 0 {
            return;
        }
        let Some(worker) = &self.worker else {
            return;
        };
        let conflict = match b.get_conflict() {
            1 => Conflict::Skip,
            2 => Conflict::Overwrite,
            _ => Conflict::Rename,
        };
        self.export = Arc::default();
        let selection = self
            .rows
            .selection
            .borrow()
            .iter()
            .map(|&i| self.rows.paths[i].0.clone())
            .collect();
        if worker
            .jobs
            .send(Job::Export {
                output,
                prefix: prefix(&b.get_path()),
                selection,
                convert,
                conflict,
                cancel: self.export.clone(),
            })
            .is_ok()
        {
            b.set_exporting(true);
            b.set_status(tr!("正在导出…").into());
        }
    }
}

pub(super) fn install<C: ManagerController>(wiring: &Wiring<C>) {
    let Some(window) = wiring.window.upgrade() else {
        return;
    };
    let browser = window.global::<Browser>();
    browser.set_available(true);
    let state = Rc::new(RefCell::new(Explorer::default()));
    macro_rules! bind{
        ($callback:ident, |$view:ident,$explorer:ident,$w:ident $(,$arg:ident)*|$body:expr)=>{
            {
                let state=state.clone();
                let $w=wiring.clone();
                browser.$callback(move|$($arg),*|{
                    let Some(window)=$w.window.upgrade() else{return;};
                    let $view=&window.global::<Browser>();
                    let $explorer=&mut *state.borrow_mut();
                    $body
                });
            }
        };
    }
    bind!(on_start, |b, s, w| {
        let games = w
            .controller
            .borrow()
            .browser_games()
            .into_iter()
            .map(|(id, title)| BrowserRow {
                name: title.into(),
                path: id.into(),
                ..Default::default()
            })
            .collect::<Vec<_>>();
        b.set_games(ModelRc::from(games.as_slice()));
        s.open(b, &w);
    });
    bind!(on_close, |b, s, w| s.reset(b));
    bind!(on_poll, |b, s, w| s.poll(b));
    bind!(on_toggle_folder, |b, s, w, path| {
        if !s.expanded.remove(path.as_str()) {
            s.expanded.insert(path.to_string());
        }
        s.rebuild_tree(b);
    });
    bind!(on_tree_file, |b, s, w, path| s.select_tree_file(b, &path));
    bind!(on_go, |b, s, w, path| s.go(b, &path, true));
    bind!(on_choose, |b, s, w, i, ctrl, shift| s
        .choose(b, i as usize, ctrl, shift));
    bind!(on_visible_rows, |_b, s, w, i, count| s
        .visible(i as usize, count as usize));
    bind!(on_sound, |b, s, w, action, value| s
        .sound(b, &action, value));
    bind!(on_action, |b, s, w, action| {
        if action == "open" || action == "refresh" {
            s.open(b, &w);
        } else {
            s.action(b, &action);
        }
    });
    let weak = wiring.window.clone();
    browser.on_export_files(move |convert| {
        let weak = weak.clone();
        let state = state.clone();
        let Some(window) = weak.upgrade() else {
            return;
        };
        let id = window.global::<Browser>().get_game_id();
        pick_output(Box::new(move |result| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let b = window.global::<Browser>();
            if b.get_game_id() != id {
                return;
            }
            match result {
                Ok(output) => state.borrow_mut().export(&b, output, convert),
                Err(e) => b.set_status(e.into()),
            }
        }));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaving_browser_cancels_jobs_and_disconnects_the_worker() {
        let (jobs, rx) = mpsc::channel();
        let (tx, events) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let mut explorer = Explorer::default();
        explorer.worker = Some(Worker {
            jobs,
            events,
            stop: stop.clone(),
        });
        let flags = [
            stop,
            explorer.preview.clone(),
            explorer.export.clone(),
            explorer.thumbnails.clone(),
        ];
        drop(explorer);
        assert!(flags.iter().all(|flag| flag.load(Ordering::Relaxed)));
        assert!(matches!(
            rx.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
        assert!(tx.send(Event::Done(String::new())).is_err());
    }
    #[test]
    fn hex_page_preserves_offsets_ascii_and_partial_rows() {
        let data = HexPage {
            offset: 4096,
            bytes: vec![0, 32, b'A', 126, 127, 255],
            notify: ModelNotify::default(),
        };
        assert_eq!(data.row_count(), 6);
        for (i, expected) in ["·", " ", "A", "~", "·", "·"].iter().enumerate() {
            assert_eq!(data.row_data(i).unwrap().ascii.as_str(), *expected);
        }
        assert_eq!(data.row_data(5).unwrap().offset.as_str(), "00001005");
        assert_eq!(data.row_data(5).unwrap().hex.as_str(), "FF");
        assert!(data.row_data(6).is_none());
        #[cfg(target_pointer_width = "64")]
        assert_eq!(
            HexPage {
                offset: 1usize << 32,
                ..data
            }
            .row_data(0)
            .unwrap()
            .offset
            .as_str(),
            "100000000"
        );
    }

    fn listing(
        index: Arc<Index>,
        directory: &str,
        search: &str,
        recursive: bool,
        sort: &str,
        reverse: bool,
    ) -> Rows {
        let request = Listing {
            directory: directory.to_owned(),
            search: search.to_owned(),
            recursive,
            sort: sort.to_owned(),
            reverse,
        };
        Rows {
            paths: request.paths(&index),
            index,
            recursive,
            ..Default::default()
        }
    }
    #[test]
    fn tree_file_keeps_scroll_model_and_does_not_reveal_parent() {
        use slint::platform::{
            Platform, WindowAdapter,
            software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
        };
        struct PlatformStub;
        impl Platform for PlatformStub {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
                Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
            }
        }
        slint::platform::set_platform(Box::new(PlatformStub)).unwrap();
        let adapter = shinki_emu_manager_ui_slint::SlintManagerAdapter::new().unwrap();
        let b = adapter.window().global::<Browser>();
        let mut state = Explorer::default();
        let index = Arc::new(Index::new(
            (0..500)
                .map(|id| Entry {
                    id,
                    path: format!("logical/bg/{id:03}.png"),
                    size: 1,
                    formats: vec![Format::Png],
                })
                .collect(),
        ));
        state.rows = Rc::new(listing(index.clone(), "", "", false, "name", false));
        state.expanded = BTreeSet::from(["".into(), "logical".into(), "logical/bg".into()]);
        state.rebuild_tree(&b);
        let tree = b.get_tree();
        state.select_tree_file(&b, "logical/bg/480.png");
        assert!(
            b.get_tree() == tree,
            "selecting an already visible file replaced the tree"
        );
        assert_eq!(b.get_tree_current(), -1);
        assert_eq!(state.pending_file.as_deref(), Some("logical/bg/480.png"));
        assert_eq!(b.get_path().as_str(), "logical/bg");
        state.pending_file = None;
        state.rows = Rc::new(listing(index, "logical/bg", "", false, "name", false));
        let rows = state.rows.clone();
        state.select_tree_file(&b, "logical/bg/481.png");
        assert!(b.get_tree() == tree && Rc::ptr_eq(&state.rows, &rows));
        assert_eq!(b.get_current(), 481);
        assert_eq!(b.get_selected_path().as_str(), "logical/bg/481.png");
        assert_eq!(state.back.len(), 1);
        state.go(&b, "logical", true);
        assert!(b.get_tree() == tree);
        assert_eq!(b.get_tree_current(), 1);
        state.go(&b, "logical/bg", true);
        assert!(b.get_tree() == tree);
        assert_eq!(b.get_tree_current(), 2);
    }

    #[test]
    fn tree_orders_siblings_and_preserves_collapsed_descendants() {
        let index = Arc::new(Index::new(
            [
                "a/z.txt",
                "a/deep/file",
                "a/deep/b/c/d/e/f/g/h/i/end",
                "a-2/file",
                "a/a.txt",
            ]
            .into_iter()
            .enumerate()
            .map(|(id, path)| Entry {
                id: id as u64,
                path: path.into(),
                size: 1,
                formats: vec![],
            })
            .collect(),
        ));
        let mut expanded = BTreeSet::from([String::new(), "a".to_owned(), "a/deep".to_owned()]);
        let rows = |expanded: &BTreeSet<String>| {
            let tree = Tree::new(index.clone(), expanded);
            (0..tree.row_count())
                .map(|i| tree.row_data(i).unwrap().path.to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            rows(&expanded),
            [
                "",
                "a",
                "a/deep",
                "a/deep/b",
                "a/deep/file",
                "a/a.txt",
                "a/z.txt",
                "a-2"
            ]
        );
        expanded.remove("a");
        assert_eq!(rows(&expanded), ["", "a", "a-2"]);
        let path = "a/deep/b/c/d/e/f/g/h/i";
        expanded.extend(path.match_indices('/').map(|(i, _)| path[..i].to_owned()));
        expanded.insert(path.to_owned());
        let tree = Tree::new(index.clone(), &expanded);
        let end = (0..tree.row_count())
            .map(|i| tree.row_data(i).unwrap())
            .find(|n| n.name == "end")
            .unwrap();
        assert!(!end.folder);
        assert_eq!(end.depth, 11);
        assert_eq!(
            listing(index.clone(), "a", "file", true, "name", false).row_count(),
            1
        );
        assert_eq!(
            listing(index, "", "file", true, "name", false).row_count(),
            2
        );
    }

    #[test]
    fn direct_and_recursive_views_share_the_same_entries() {
        let index = Arc::new(Index::new(vec![
            Entry {
                id: 2,
                path: "logical/bg/a.png".into(),
                size: 11,
                formats: vec![Format::Png],
            },
            Entry {
                id: 1,
                path: "archive/bg/a.png".into(),
                size: 11,
                formats: vec![],
            },
        ]));
        let root = listing(index.clone(), "", "", true, "name", false);
        assert_eq!(root.row_count(), 2);
        assert!(root.row_data(0).unwrap().folder);
        let recursive = listing(index.clone(), "logical", "PNG", true, "name", false);
        assert_eq!(recursive.row_count(), 1);
        assert_eq!(recursive.file(0).unwrap().id, 2);
        assert_eq!(
            listing(index, "logical", "PNG", false, "size", false).row_count(),
            0
        );
    }
    #[test]
    fn large_directory_sorts_without_materializing_ui_objects() {
        let index = Arc::new(Index::new(
            (0..100_000)
                .map(|i| Entry {
                    id: i,
                    path: format!("logical/voice/{i:05}.pcm"),
                    size: i,
                    formats: vec![],
                })
                .collect(),
        ));
        let rows = listing(index, "logical/voice", "", false, "size", true);
        assert_eq!(rows.row_count(), 100_000);
        assert_eq!(rows.file(0).unwrap().id, 99_999);
        assert_eq!(rows.file(99_999).unwrap().id, 0);
        assert!(rows.thumbnails.borrow().is_empty());
    }
}
