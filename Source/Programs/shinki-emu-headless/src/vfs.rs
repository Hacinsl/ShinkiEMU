//! Inspect a core's read-only resource VFS without opening a game session.
use crate::{Error, Result, files};
use clap::{Args, ValueEnum};
use serde::Serialize;
use shinki_emu_core_host::{Entry, FamilyProviderRegistry, Format, LoadedFamilyPlugin};
use std::{
    fs::File,
    io::Write,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ReadFormat {
    Raw,
    Png,
    Wav,
    Utf8,
}

impl From<ReadFormat> for Format {
    fn from(value: ReadFormat) -> Self {
        match value {
            ReadFormat::Raw => Self::Raw,
            ReadFormat::Png => Self::Png,
            ReadFormat::Wav => Self::Wav,
            ReadFormat::Utf8 => Self::Utf8,
        }
    }
}

#[derive(Debug, Clone, Args)]
pub struct Arguments {
    /// Path to a core ZIP, unpacked core directory, or shared library.
    #[arg(long)]
    pub core: String,
    /// Game directory to expose through the core's VFS.
    #[arg(long)]
    pub game_dir: PathBuf,
    /// Only list entries whose VFS path starts with this prefix.
    #[arg(long)]
    pub prefix: Option<String>,
    /// Only list entries whose VFS path contains this text, case-insensitively.
    #[arg(long)]
    pub filter: Option<String>,
    /// Read one exact VFS entry path instead of listing entries.
    #[arg(long)]
    pub read: Option<String>,
    /// Destination for --read (created or overwritten).
    #[arg(long)]
    pub output: Option<PathBuf>,
    /// Representation to read with --read.
    #[arg(long, value_enum, default_value_t = ReadFormat::Raw)]
    pub format: ReadFormat,
    /// Maximum number of entries to list.
    #[arg(long)]
    pub limit: Option<usize>,
}

#[derive(Serialize)]
struct ListedEntry<'a> {
    id: u64,
    path: &'a str,
    size: u64,
    formats: Vec<&'static str>,
}

fn format_names(entry: &Entry) -> Vec<&'static str> {
    entry
        .formats
        .iter()
        .map(|format| match format {
            Format::Raw => "raw",
            Format::Png => "png",
            Format::Wav => "wav",
            Format::Utf8 => "utf8",
        })
        .collect()
}

fn run(args: Arguments) -> Result<()> {
    let temp = tempfile::tempdir()?;
    let game = std::fs::canonicalize(&args.game_dir)?;
    let library = files::library(Path::new(&args.core), &temp.path().join("core"))?;
    let plugin = LoadedFamilyPlugin::load_for_game(library, &game)
        .map_err(|error| Error::Run(error.to_string()))?;
    let plugin_id = plugin.manager_descriptor().plugin_id.clone();
    let mut registry = FamilyProviderRegistry::new();
    registry
        .register_provider(plugin)
        .map_err(|error| Error::Run(error.to_string()))?;
    let session = registry
        .browse(&plugin_id, &game)
        .map_err(|error| Error::Run(error.to_string()))?;
    if let Some(path) = args.read.as_deref() {
        let output = args
            .output
            .as_deref()
            .ok_or_else(|| Error::Run("--read requires --output".into()))?;
        read_entry(&session, path, args.format.into(), output)
    } else {
        list_entries(
            &session,
            args.prefix.as_deref(),
            args.filter.as_deref(),
            args.limit,
        )
    }
}

fn read_entry(
    session: &shinki_emu_core_host::BrowserSession,
    path: &str,
    format: Format,
    output: &Path,
) -> Result<()> {
    let entries = session.entries()?;
    let entry = entries
        .iter()
        .find(|entry| entry.path == path)
        .ok_or_else(|| Error::Run(format!("VFS entry not found: {path}")))?;
    if format != Format::Raw && !entry.formats.contains(&format) {
        return Err(Error::Run(format!(
            "VFS entry {path} does not provide the requested representation"
        )));
    }
    let mut file = File::create(output)?;
    let mut buffer = vec![0u8; 1024 * 1024];
    let mut offset = 0u64;
    loop {
        let count = session.read(entry.id, format, offset, &mut buffer)?;
        if count == 0 {
            break;
        }
        file.write_all(&buffer[..count])?;
        offset = offset
            .checked_add(count as u64)
            .ok_or_else(|| Error::Run("VFS entry exceeds byte range".into()))?;
    }
    println!(
        "{}",
        serde_json::json!({
            "path": entry.path,
            "format": match format {
                Format::Raw => "raw",
                Format::Png => "png",
                Format::Wav => "wav",
                Format::Utf8 => "utf8",
            },
            "bytes": offset,
            "output": output.display().to_string(),
        })
    );
    Ok(())
}

fn list_entries(
    session: &shinki_emu_core_host::BrowserSession,
    prefix: Option<&str>,
    filter: Option<&str>,
    limit: Option<usize>,
) -> Result<()> {
    let entries = session.entries()?;
    let needle = filter.map(str::to_ascii_lowercase);
    let mut stdout = std::io::BufWriter::new(std::io::stdout().lock());
    let mut count = 0usize;
    for entry in entries {
        if let Some(prefix) = prefix
            && !entry.path.starts_with(prefix)
        {
            continue;
        }
        if let Some(needle) = needle.as_deref()
            && !entry.path.to_ascii_lowercase().contains(needle)
        {
            continue;
        }
        if limit.is_some_and(|limit| count >= limit) {
            break;
        }
        let listed = ListedEntry {
            id: entry.id,
            path: &entry.path,
            size: entry.size,
            formats: format_names(&entry),
        };
        serde_json::to_writer(&mut stdout, &listed)?;
        stdout.write_all(b"\n")?;
        count += 1;
    }
    stdout.flush()?;
    eprintln!("{count} entries");
    Ok(())
}

pub fn run_cli(arguments: Arguments) -> ExitCode {
    match run(arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
