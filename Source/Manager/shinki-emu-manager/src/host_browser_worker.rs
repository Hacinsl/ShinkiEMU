//! The core and its file handles never leave the browser worker.
use super::*;
use crate::browser::{BrowserSession, BrowserSource};
use crate::browser_export::Exporter;
use encoding_rs::{CoderResult, Decoder, Encoding};
use std::{
    collections::BTreeSet,
    io::{self, Cursor},
    path::Path,
    sync::mpsc::{Receiver, Sender},
    time::{Duration, Instant},
};

const PAGE: usize = 4096;
const MAX_PREVIEW: usize = 64 * 1024 * 1024;

pub(super) enum Job {
    List(Listing, Arc<AtomicBool>),
    Preview(Entry, usize, Option<&'static Encoding>, Arc<AtomicBool>),
    Thumbnail(Entry, Arc<AtomicBool>),
    Export {
        output: PathBuf,
        prefix: String,
        selection: BTreeSet<String>,
        convert: bool,
        conflict: Conflict,
        cancel: Arc<AtomicBool>,
    },
}

pub(super) enum Event {
    Rows(Arc<AtomicBool>, Paths, bool),
    Index(Arc<Index>),
    Error(String),
    Preview(Arc<AtomicBool>, Result<Content, String>),
    Thumbnail(u64, Option<image::RgbaImage>),
    Progress(String),
    Done(String),
}
pub(super) enum Content {
    Bitmap(image::RgbaImage),
    Audio(Vec<u8>),
    Text(String, bool),
}

pub(super) fn run(
    source: BrowserSource,
    jobs: Receiver<Job>,
    out: Sender<Event>,
    stop: Arc<AtomicBool>,
) {
    let game = source.location.clone();
    let result = source.open().and_then(|session| {
        let mut entries = Vec::new();
        session
            .visit_pages(512, |page| {
                if stop.load(Ordering::Relaxed) {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                entries.extend_from_slice(page);
                Ok(())
            })
            .map_err(|e| e.to_string())?;
        let index = Arc::new(Index::new(entries));
        if out.send(Event::Index(index.clone())).is_err() {
            return Ok(());
        }
        let mut manual = None;
        while let Ok(job) = jobs.recv() {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            let event = match job {
                Job::List(list, cancel) => {
                    if cancel.load(Ordering::Relaxed) {
                        continue;
                    }
                    let rows = list.paths(&index);
                    Event::Rows(cancel, rows, list.recursive && !list.search.is_empty())
                }
                Job::Preview(entry, page, encoding, cancel) => {
                    if cancel.load(Ordering::Relaxed) {
                        continue;
                    }
                    let result = if let Some(encoding) = encoding.filter(|_| is_text(&entry)) {
                        read_text_page(
                            &mut manual,
                            &entry,
                            encoding,
                            page,
                            &cancel,
                            |offset, buf| session.read(entry.id, Format::Raw, offset, buf),
                        )
                    } else {
                        manual = None;
                        preview(&session, &entry, page, &cancel, false)
                    }
                    .map_err(|e| e.to_string());
                    Event::Preview(cancel, result)
                }
                Job::Thumbnail(entry, cancel) => {
                    if cancel.load(Ordering::Relaxed) {
                        continue;
                    }
                    let pixels = match preview(&session, &entry, 0, &cancel, true) {
                        Ok(Content::Bitmap(image)) => Some(image),
                        _ => None,
                    };
                    Event::Thumbnail(entry.id, pixels)
                }
                Job::Export {
                    output,
                    prefix,
                    selection,
                    convert,
                    conflict,
                    cancel,
                } => {
                    let result = Exporter::new(&output, &game, conflict).map(|mut exporter| {
                        let files: Vec<_> = index
                            .files
                            .iter()
                            .filter(|f| selected(&f.path, &selection))
                            .collect();
                        let mut counts = [0usize; 4];
                        let mut last = None;
                        let mut tick = Instant::now();
                        for (n, entry) in files.iter().enumerate() {
                            if cancel.load(Ordering::Relaxed) || stop.load(Ordering::Relaxed) {
                                return tr!("已取消").to_owned();
                            }
                            let relative = entry.path.strip_prefix(&prefix).unwrap_or(&entry.path);
                            let format = if convert { best(entry) } else { Format::Raw };
                            let name = output_name(relative, format);
                            if n == 0 || tick.elapsed() >= Duration::from_millis(100) {
                                let _ = out.send(Event::Progress(format!(
                                    "{}/{}  {name}",
                                    n + 1,
                                    files.len()
                                )));
                                tick = Instant::now();
                            }
                            match exporter.write(&name, &cancel, |offset, bytes| {
                                let n = session.read(entry.id, format, offset, bytes)?;
                                if format == Format::Raw {
                                    check_raw_length(entry.size, offset, n)?;
                                }
                                Ok(n)
                            }) {
                                Ok(true) => {
                                    counts[0] += 1;
                                    if convert && format == Format::Raw {
                                        counts[3] += 1;
                                    }
                                }
                                Ok(false) => counts[1] += 1,
                                Err(e) => {
                                    counts[2] += 1;
                                    last = Some(format!("  {name} · {e}"));
                                }
                            }
                        }
                        if cancel.load(Ordering::Relaxed) {
                            return tr!("已取消").to_owned();
                        }
                        format!(
                            "{} {} · {} {} · {} {} · {} {}{}",
                            tr!("导出完成"),
                            counts[0],
                            tr!("跳过"),
                            counts[1],
                            tr!("原格式"),
                            counts[3],
                            tr!("失败"),
                            counts[2],
                            last.unwrap_or_default()
                        )
                    });
                    Event::Done(result.unwrap_or_else(|e| e.to_string()))
                }
            };
            if out.send(event).is_err() {
                break;
            }
        }
        Ok(())
    });
    if let Err(e) = result {
        let _ = out.send(Event::Error(e));
    }
}

fn selected(path: &str, selection: &BTreeSet<String>) -> bool {
    selection.contains(path)
        || path
            .match_indices('/')
            .any(|(i, _)| selection.contains(&path[..i]))
}

fn check_raw_length(expected: u64, offset: u64, n: usize) -> io::Result<()> {
    if offset
        .checked_add(n as u64)
        .is_none_or(|end| end > expected)
    {
        Err(io::ErrorKind::InvalidData.into())
    } else if n == 0 && offset < expected {
        Err(io::ErrorKind::UnexpectedEof.into())
    } else {
        Ok(())
    }
}

pub(super) fn best(entry: &Entry) -> Format {
    [Format::Png, Format::Wav, Format::Utf8]
        .into_iter()
        .find(|f| entry.formats.contains(f))
        .unwrap_or(Format::Raw)
}
fn output_name(relative: &str, format: Format) -> String {
    let ext = match format {
        Format::Raw => return relative.to_owned(),
        Format::Png => "png",
        Format::Wav => "wav",
        Format::Utf8 => "txt",
    };
    Path::new(relative)
        .with_extension(ext)
        .to_string_lossy()
        .into_owned()
}

pub(super) fn is_text(entry: &Entry) -> bool {
    match best(entry) {
        Format::Utf8 => true,
        Format::Raw => entry.path.rsplit_once('.').is_some_and(|(_, ext)| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "txt"
                    | "json"
                    | "ini"
                    | "csv"
                    | "xml"
                    | "lua"
                    | "ks"
                    | "tjs"
                    | "cfg"
                    | "tsv"
                    | "log"
                    | "srt"
                    | "ass"
                    | "md"
            )
        }),
        _ => false,
    }
}

// Stateful decoding keeps a split lead byte or surrogate for the following
// page. Forward reads retain only the decoder, backward reads replay the prefix.
struct TextCursor {
    id: u64,
    encoding: &'static Encoding,
    next: usize,
    decoder: Decoder,
}

fn read_text_page(
    cursor: &mut Option<TextCursor>,
    entry: &Entry,
    encoding: &'static Encoding,
    page: usize,
    cancel: &AtomicBool,
    mut read: impl FnMut(u64, &mut [u8]) -> io::Result<usize>,
) -> io::Result<Content> {
    let mut state = cursor
        .take()
        .filter(|c| c.id == entry.id && c.encoding == encoding && c.next <= page)
        .unwrap_or_else(|| TextCursor {
            id: entry.id,
            encoding,
            next: 0,
            decoder: encoding.new_decoder_with_bom_removal(),
        });
    let mut bytes = [0; PAGE];
    let mut text = String::with_capacity(4 * PAGE + 16);
    loop {
        let mut offset = state
            .next
            .checked_mul(PAGE)
            .ok_or(io::ErrorKind::InvalidInput)? as u64;
        let remaining = entry
            .size
            .checked_sub(offset)
            .ok_or(io::ErrorKind::UnexpectedEof)?;
        let len = remaining.min(PAGE as u64) as usize;
        let mut used = 0;
        while used < len {
            if cancel.load(Ordering::Relaxed) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let n = read(offset, &mut bytes[used..len])?;
            if n == 0 || n > len - used {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            used += n;
            offset += n as u64;
        }
        let last = offset == entry.size;
        text.clear();
        let (status, consumed, _) = state
            .decoder
            .decode_to_string(&bytes[..len], &mut text, last);
        if !matches!(status, CoderResult::InputEmpty) || consumed != len {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if state.next == page {
            if !last {
                state.next += 1;
                *cursor = Some(state);
            }
            return Ok(Content::Text(text, !last));
        }
        if last {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        state.next += 1;
    }
}

fn preview(
    session: &BrowserSession,
    entry: &Entry,
    page: usize,
    cancel: &AtomicBool,
    thumb: bool,
) -> io::Result<Content> {
    let format = best(entry);
    let ext = entry
        .path
        .rsplit_once('.')
        .map(|p| p.1.to_ascii_lowercase())
        .unwrap_or_default();
    let bitmap = format == Format::Png
        || (format == Format::Raw
            && matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp"));
    let audio = format == Format::Wav || (format == Format::Raw && ext == "wav");
    let text = is_text(entry);
    let max = if bitmap || audio { MAX_PREVIEW } else { PAGE };
    let start = page.checked_mul(PAGE).ok_or(io::ErrorKind::InvalidInput)?;
    // Read ahead so a multibyte character belongs to the page where it starts.
    let limit = max + if text { 4 } else { 1 };
    let mut bytes = Vec::new();
    let mut buffer = vec![0; 65536];
    while bytes.len() < limit {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let count = (limit - bytes.len()).min(buffer.len());
        let n = session.read(
            entry.id,
            format,
            start as u64 + bytes.len() as u64,
            &mut buffer[..count],
        )?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..n]);
    }
    if text {
        return Ok(text_page(&bytes, start != 0));
    }
    let more = bytes.len() > max;
    if more && (bitmap || audio) {
        return Err(io::Error::other(tr!("预览超出大小限制")));
    }
    bytes.truncate(max);
    if bitmap {
        let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(16384);
        limits.max_image_height = Some(16384);
        limits.max_alloc = Some(128 * 1024 * 1024);
        reader.limits(limits);
        let image = reader.decode().map_err(io::Error::other)?;
        return Ok(Content::Bitmap(if thumb {
            image.thumbnail(64, 64).into_rgba8()
        } else {
            image.into_rgba8()
        }));
    }
    if audio {
        return Ok(Content::Audio(bytes));
    }
    let content = {
        use std::fmt::Write;
        let mut hex = String::new();
        for (i, row) in bytes.chunks(8).enumerate() {
            let _ = write!(hex, "{:08X}  ", start + i * 8);
            for b in row {
                let _ = write!(hex, "{b:02X} ");
            }
            hex.push('\n');
        }
        hex
    };
    Ok(Content::Text(content, more))
}

fn text_page(bytes: &[u8], continuation: bool) -> Content {
    let skipped = if continuation {
        bytes
            .iter()
            .take(3)
            .take_while(|&&b| b & 0xc0 == 0x80)
            .count()
    } else {
        0
    };
    let mut end = PAGE.min(bytes.len());
    while end < bytes.len() && bytes[end] & 0xc0 == 0x80 {
        end += 1;
    }
    Content::Text(
        String::from_utf8_lossy(&bytes[skipped..end]).into_owned(),
        end < bytes.len(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Use an isolated, trusted fixture with a previewable logical image.
    #[test]
    #[ignore = "requires SHINKI_VFS_LIBRARY, SHINKI_VFS_PLUGIN and SHINKI_VFS_FIXTURE"]
    fn artifact_preview_matches_directory_export() {
        use shinki_emu_core_host::{FamilyProviderRegistry, LoadedFamilyPlugin};
        let id = std::env::var("SHINKI_VFS_PLUGIN").unwrap();
        let dll = std::env::var_os("SHINKI_VFS_LIBRARY").unwrap();
        let game = PathBuf::from(std::env::var_os("SHINKI_VFS_FIXTURE").unwrap());
        let source = BrowserSource::new(game.clone(), move || {
            let mut registry = FamilyProviderRegistry::new();
            registry
                .register_provider(LoadedFamilyPlugin::load_for_plugin(dll, &id).unwrap())
                .unwrap();
            registry.browse(&id, &game).map_err(|e| e.to_string())
        });
        let (tx, jobs) = mpsc::channel();
        let (out, rx) = mpsc::channel();
        let active = || Arc::new(AtomicBool::new(false));
        let thread = std::thread::spawn(move || run(source, jobs, out, active()));
        let receive = || rx.recv_timeout(Duration::from_secs(60)).unwrap();
        let Event::Index(index) = receive() else {
            panic!("mount failed")
        };
        let image = index
            .files
            .iter()
            .find(|f| f.path.starts_with("logical/") && f.formats.contains(&Format::Png))
            .unwrap();
        tx.send(Job::Preview(image.clone(), 0, None, active()))
            .unwrap();
        let Event::Preview(_, Ok(Content::Bitmap(pixels))) = receive() else {
            panic!("preview failed")
        };
        let output = tempfile::tempdir().unwrap();
        let directory = image.path.rsplit_once('/').unwrap().0;
        tx.send(Job::Export {
            output: output.path().into(),
            prefix: String::new(),
            selection: BTreeSet::from([directory.to_owned()]),
            convert: true,
            conflict: Conflict::Rename,
            cancel: active(),
        })
        .unwrap();
        loop {
            match receive() {
                Event::Done(_) => break,
                Event::Progress(_) => (),
                _ => panic!("unexpected export event"),
            }
        }
        drop(tx);
        thread.join().unwrap();
        let exported = output.path().join(output_name(&image.path, Format::Png));
        assert_eq!(image::open(exported).unwrap().into_rgba8(), pixels);
    }

    #[test]
    fn raw_export_rejects_short_or_oversize_output() {
        assert!(check_raw_length(12, 10, 0).is_err());
        assert!(check_raw_length(12, 10, 3).is_err());
        assert!(check_raw_length(12, 10, 2).is_ok());
        assert!(check_raw_length(12, 12, 0).is_ok());
    }
    #[test]
    fn preview_encoding_survives_short_reads_and_page_boundaries() {
        for (label, sample) in [
            ("gb18030", "简体中文"),
            ("big5", "繁體中文"),
            ("shift_jis", "日本語"),
            ("euc-kr", "한국어"),
            ("utf-8", "空色"),
            ("windows-1252", "café"),
            ("utf-16le", "🎵中文"),
            ("utf-16be", "🎵中文"),
        ] {
            let encoding = Encoding::for_label(label.as_bytes()).unwrap();
            let utf16 = label.starts_with("utf-16");
            let expected = "x".repeat(if utf16 { PAGE / 2 - 2 } else { PAGE - 1 }) + sample;
            let bytes = if utf16 {
                std::iter::once(0xfeffu16)
                    .chain(expected.encode_utf16())
                    .flat_map(|v| {
                        if label == "utf-16le" {
                            v.to_le_bytes()
                        } else {
                            v.to_be_bytes()
                        }
                    })
                    .collect::<Vec<_>>()
            } else {
                let (bytes, _, errors) = encoding.encode(&expected);
                assert!(!errors);
                bytes.into_owned()
            };
            let entry = Entry {
                id: 1,
                path: "text.txt".into(),
                size: bytes.len() as u64,
                formats: vec![Format::Utf8],
            };
            let mut state = None;
            let mut page = |n| {
                let Content::Text(text, more) = read_text_page(
                    &mut state,
                    &entry,
                    encoding,
                    n,
                    &AtomicBool::new(false),
                    |offset, dst| {
                        let src = &bytes[offset as usize..];
                        let len = dst.len().min(src.len()).min(17);
                        dst[..len].copy_from_slice(&src[..len]);
                        Ok(len)
                    },
                )
                .unwrap() else {
                    panic!()
                };
                assert_eq!(more, n == 0);
                text
            };
            let first = page(0);
            assert_eq!(first.clone() + &page(1), expected, "{label}");
            assert_eq!(page(0), first);
            assert_eq!(best(&entry), Format::Utf8);
        }
    }

    #[test]
    fn encoding_control_only_for_text() {
        let mut e = Entry {
            id: 7,
            path: "config.INI".into(),
            size: 1,
            formats: vec![],
        };
        assert!(is_text(&e));
        e.path = "unknown.bin".into();
        assert!(!is_text(&e));
        e.formats.push(Format::Utf8);
        assert!(is_text(&e));
        e.formats.push(Format::Png);
        assert!(!is_text(&e));
    }

    #[test]
    fn text_does_not_split_or_duplicate_a_character_between_pages() {
        let content = "x".repeat(PAGE - 1) + "空色";
        let Content::Text(first, true) = text_page(content.as_bytes(), false) else {
            panic!()
        };
        let Content::Text(second, false) = text_page(&content.as_bytes()[PAGE..], true) else {
            panic!()
        };
        assert_eq!(first + &second, content);
    }
    #[test]
    fn directory_selection_respects_component_boundaries() {
        let selection = BTreeSet::from(["archive/voice".to_owned(), "logical/a".to_owned()]);
        assert!(selected("logical/a", &selection));
        assert!(selected("archive/voice/01/v.bin", &selection));
        assert!(!selected("archive/voice2/01/v.bin", &selection));
    }
    #[test]
    fn conversion_preserves_folders() {
        assert_eq!(output_name("a.b/foo.xxx", Format::Png), "a.b/foo.png");
        assert_eq!(output_name("a.b/bar", Format::Wav), "a.b/bar.wav");
        assert_eq!(output_name("a.b/bar", Format::Raw), "a.b/bar");
    }
}
