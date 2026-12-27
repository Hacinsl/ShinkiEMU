use super::formats::extension;
use super::*;

pub fn media_path(path: &Path) -> bool {
    [
        "iso", "cso", "chd", "pbp", "d88", "nhd", "hdi", "fdi", "hdm", "nro", "nsp", "xci",
    ]
    .iter()
    .any(|ext| extension(path, ext))
}

pub(crate) fn is_media(hit: &EngineDetection) -> bool {
    matches!(
        hit.format.as_str(),
        "psp-iso" | "psp-cso" | "psp-chd" | "psp-pbp" | "pc98-disk" | "switch-image"
    )
}

pub fn retain_directory_hits(hits: &mut Vec<EngineDetection>) {
    hits.retain(|hit| !hit.is_media_image());
}

pub fn media_identity(name: &str, hits: &[EngineDetection]) -> Option<(String, String)> {
    let id = hits.iter().find_map(|hit| hit.disc_id.as_ref())?;
    let stem = Path::new(name).file_stem()?.to_str()?;
    Some((format!("psp-{id}"), format!("{stem} [{id}]")))
}

// A document URI can be opaque. Use its display name for format selection,
// and the provider's actual lookup key for reads.
pub fn detect_media<T: DetectionTree>(
    tree: &T,
    key: &Path,
    name: &Path,
    cancel: &NativeCancellation,
) -> Result<Vec<EngineDetection>, DetectionError> {
    if !media_path(name) || name.file_name() != Some(name.as_os_str()) {
        return Ok(Vec::new());
    }
    struct Selected<'a, T>(&'a T, &'a Path);
    impl<T: DetectionTree> DetectionTree for Selected<'_, T> {
        fn entries(
            &self,
            _: &Path,
            _: usize,
            _: &mut dyn FnMut(OsString, EntryKind) -> DetectionResult<()>,
        ) -> DetectionResult<()> {
            Ok(())
        }
        fn kind(&self, _: &Path) -> io::Result<EntryKind> {
            Ok(EntryKind::File)
        }
        fn open(&self, _: &Path) -> io::Result<Option<(DetectionFile, u64)>> {
            self.0.open(self.1)
        }
    }
    detect_tree_at(&Selected(tree, key), name, cancel, None).map(|v| v.0)
}

fn serial(raw: &[u8]) -> Option<String> {
    let prefix = raw.get(..4)?;
    let start = if raw.get(4) == Some(&b'-') { 5 } else { 4 };
    let digits = raw.get(start..start + 5)?;
    if !prefix.iter().all(u8::is_ascii_uppercase) || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    Some(format!(
        "{}-{}",
        std::str::from_utf8(prefix).ok()?,
        std::str::from_utf8(digits).ok()?
    ))
}

fn sfo_id(data: &[u8]) -> Option<String> {
    if !data.starts_with(b"\0PSF") || data.len() < 20 {
        return None;
    }
    let word = |i| formats::u32le(data, i) as usize;
    let keys = word(8);
    let values = word(12);
    for row in data[20..].chunks_exact(16).take(word(16)) {
        let key = keys.checked_add(u16::from_le_bytes([row[0], row[1]]) as usize)?;
        if data.get(key..)?.starts_with(b"DISC_ID\0") {
            let start = values.checked_add(formats::u32le(row, 12) as usize)?;
            return serial(data.get(start..)?);
        }
    }
    None
}

impl<T: DetectionTree> Scan<'_, T> {
    pub(super) fn psp_match(&mut self, format: &str, id: Option<String>) -> DetectionResult<()> {
        self.matched("psp", format)?;
        if let Some(hit) = self.matches.iter_mut().find(|h| h.format == format) {
            hit.disc_id = id;
        }
        Ok(())
    }

    pub(super) fn psp_container(
        &mut self,
        path: &Path,
        source: &mut Source,
        head: &[u8],
    ) -> DetectionResult<bool> {
        let mut sector = [0u8; 2048];
        let format = if extension(path, "iso") && source.length >= 0x8800 {
            self.read_at(source, 0x8000, &mut sector)?;
            "psp-iso"
        } else if extension(path, "cso") && head.starts_with(b"CISO") {
            let size = u64::from_le_bytes(head[8..16].try_into().unwrap());
            let block = formats::u32le(head, 16);
            let align = head[21];
            let version = head[20];
            let table = if version > 1 {
                formats::u32le(head, 4)
            } else {
                24
            };
            if !(24..=65536).contains(&table)
                || !(0x8800..=0x1_0000_0000).contains(&size)
                || !block.is_power_of_two()
                || !(2048..=65536).contains(&block)
                || version > 2
                || align > 16
                || source.length < table + 4 * (size.div_ceil(block) + 1)
            {
                return Ok(false);
            }
            let index = 32768 / block;
            let mut pair = [0; 8];
            self.read_at(source, table + 4 * index, &mut pair)?;
            let entry = formats::u32le(&pair, 0);
            let start = (entry & 0x7fffffff) << align;
            let end = (formats::u32le(&pair, 4) & 0x7fffffff) << align;
            if start < table + 4 * (size.div_ceil(block) + 1)
                || end <= start
                || end > source.length
                || end - start > 131072
            {
                return Ok(false);
            }
            let offset = (32768 % block) as usize;
            let plain = if version >= 2 {
                end - start >= block
            } else {
                entry & 0x80000000 != 0
            };
            if plain {
                if end - start < block {
                    return Ok(false);
                }
                self.read_at(source, start + offset as u64, &mut sector)?;
            } else {
                let mut compressed = vec![0; (end - start) as usize];
                self.read_at(source, start, &mut compressed)?;
                let mut decoded = vec![0; block as usize];
                if flate2::read::DeflateDecoder::new(&compressed[..])
                    .read_exact(&mut decoded)
                    .is_err()
                {
                    return Ok(false);
                }
                sector.copy_from_slice(&decoded[offset..offset + 2048]);
            }
            "psp-cso"
        } else if extension(path, "chd") && head.len() >= 124 && head.starts_with(b"MComprHD") {
            let be = |i| u32::from_be_bytes(head[i..i + 4].try_into().unwrap());
            let logical = u64::from_be_bytes(head[32..40].try_into().unwrap());
            let map = u64::from_be_bytes(head[40..48].try_into().unwrap());
            let hunk = be(56);
            let unit = be(60);
            if be(8) != 124
                || be(12) != 5
                || !(2048..=4096).contains(&unit)
                || !(2048..=1048576).contains(&hunk)
                || hunk % unit != 0
                || !(0x8800..=0x1_0000_0000).contains(&logical)
                || logical.div_ceil(hunk as u64) > 1048576
                || map < 124
                || map > source.length - 16
            {
                return Ok(false);
            }
            if be(16) != 0 {
                let mut len = [0; 4];
                self.read_at(source, map, &mut len)?;
                let len = u32::from_be_bytes(len) as u64;
                if len > 8 * 1024 * 1024 || map + 16 + len > source.length {
                    return Ok(false);
                }
            }
            let offset = (16 * unit % hunk) as usize;
            let mut buf = vec![0; hunk as usize];
            let mut reader = BudgetReader {
                scan: self,
                source,
                pos: 0,
            };
            let Ok(mut disc) = chd::Chd::open(&mut reader, None) else {
                return Ok(false);
            };
            let Ok(mut chunk) = disc.hunk(16 * unit / hunk) else {
                return Ok(false);
            };
            if chunk.read_hunk_in(&mut Vec::new(), &mut buf).is_err() {
                return Ok(false);
            }
            sector.copy_from_slice(&buf[offset..offset + 2048]);
            "psp-chd"
        } else {
            return Ok(false);
        };
        if !is_psp_umd(&sector) {
            return Ok(false);
        }
        self.psp_match(format, serial(&sector[883..893]))?;
        Ok(true)
    }

    pub(super) fn pbp_id(
        &mut self,
        source: &mut Source,
        offsets: &[u64],
    ) -> DetectionResult<Option<String>> {
        let mut bytes = vec![0; (offsets[1] - offsets[0]).min(65536) as usize];
        self.read_at(source, offsets[0], &mut bytes)?;
        Ok(sfo_id(&bytes))
    }
}

struct BudgetReader<'a, 'b, T> {
    scan: &'a mut Scan<'b, T>,
    source: &'a mut Source,
    pos: u64,
}
impl<T: DetectionTree> Read for BudgetReader<'_, '_, T> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let len = (self.source.length.saturating_sub(self.pos)).min(out.len() as u64) as usize;
        self.scan
            .read_at(self.source, self.pos, &mut out[..len])
            .map_err(io::Error::other)?;
        self.pos += len as u64;
        Ok(len)
    }
}
impl<T> Seek for BudgetReader<'_, '_, T> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.pos = match pos {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.pos.checked_add_signed(n),
            SeekFrom::End(n) => self.source.length.checked_add_signed(n),
        }
        .ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.pos)
    }
}

impl<T: DetectionTree> Scan<'_, T> {
    pub(super) fn switch_image(
        &mut self,
        path: &Path,
        source: &mut Source,
        head: &[u8],
    ) -> DetectionResult<bool> {
        if extension(path, "nro") {
            return Ok(&head[16..20] == b"NRO0"
                && (128..=source.length).contains(&formats::u32le(head, 24)));
        }
        if extension(path, "xci") && source.length >= 0x200 {
            let mut header = [0; 64];
            self.read_at(source, 256, &mut header)?;
            let offset = u64::from_le_bytes(header[48..56].try_into().unwrap());
            if header.starts_with(b"HEAD") && (512..=source.length - 16).contains(&offset) {
                let mut magic = [0; 4];
                self.read_at(source, offset, &mut magic)?;
                return Ok(&magic == b"HFS0");
            }
        }
        if extension(path, "nsp") && head.starts_with(b"PFS0") {
            let count = formats::u32le(head, 4);
            let size = formats::u32le(head, 8);
            let start = 16 + 24 * count;
            if (1..=4096).contains(&count)
                && (5..=262144).contains(&size)
                && start + size < source.length
            {
                let mut tables = vec![0; (start + size - 16) as usize];
                self.read_at(source, 16, &mut tables)?;
                let (entries, names) = tables.split_at((start - 16) as usize);
                let mut has_nca = false;
                for entry in entries.chunks_exact(24) {
                    let offset = u64::from_le_bytes(entry[..8].try_into().unwrap());
                    let length = u64::from_le_bytes(entry[8..16].try_into().unwrap());
                    let name = formats::u32le(entry, 16) as usize;
                    let Some(rest) = names.get(name..) else {
                        return Ok(false);
                    };
                    let Some(end) = rest.iter().position(|b| *b == 0) else {
                        return Ok(false);
                    };
                    if offset.saturating_add(length) > source.length - start - size {
                        return Ok(false);
                    }
                    has_nca |= length > 0 && rest[..end].ends_with(b".nca");
                }
                return Ok(has_nca);
            }
        }
        Ok(false)
    }
}
