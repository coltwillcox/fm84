//! Alt+Shift+I: an impostor hunt - files whose bytes are not what their names
//! say. A .jpg that is a PDF, a .zip that is a web page saved in its place, a
//! .txt that is gzip, and files that look encrypted where the name promises
//! a picture or text: mislabelled downloads, or the work of ransomware. Fed to
//! the panel masked, the verdict in the detail lines.

use super::*;
use std::io::Read;

/// How much of each file is read to judge it: enough for every signature
/// below, an ISO's included, and for a fair measure of its entropy.
pub const IMPOSTOR_SAMPLE: u64 = 64 * 1024;

/// Bits per byte above which bytes with no signature look encrypted.
/// Compressed and encrypted data sit just under 8; pictures' pixel data and
/// executables well below.
const SCRAMBLED_ENTROPY: f64 = 7.5;

/// The fewest bytes that entropy says anything of: random bytes in a smaller
/// sample measure lower than 7.5.
const ENTROPY_SAMPLE: usize = 1024;

/// What a file turned out to be against its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Random-looking bytes with no signature, named as a format or as text:
    /// encrypted, it seems, perhaps by ransomware, which adds a name of its own
    /// after the old one.
    Scrambled { named: String },
    /// Something else inside: another format's signature, or text.
    Disguised { found: Found, named: String },
    /// Named as a format whose signature it lacks, and nothing else either.
    Unsigned { format: &'static str },
}

/// What a disguised file holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    Format(&'static str),
    Html,
    Text,
}

impl Verdict {
    /// The verdict as the detail lines show it.
    pub fn describe(&self) -> String {
        match self {
            Verdict::Scrambled { named } => t!("Looks encrypted, named .{ext}", ext = named),
            Verdict::Disguised { found, named } => {
                let found = match found {
                    Found::Format(format) => *format,
                    Found::Html => "HTML",
                    Found::Text => t!("Text"),
                };
                t!("{found} inside, named .{ext}", found, ext = named)
            }
            Verdict::Unsigned { format } => t!("No {format} signature in it", format),
        }
    }

    /// Most alarming first: what looks encrypted, then what hides something
    /// else, then what is merely not what it claims.
    fn rank(&self) -> u8 {
        match self {
            Verdict::Scrambled { .. } => 0,
            Verdict::Disguised { .. } => 1,
            Verdict::Unsigned { .. } => 2,
        }
    }
}

/// An impostor hunt's results: the files under `base` and what each is.
#[derive(Debug)]
pub struct Impostors {
    pub base: PathBuf,
    pub found: Vec<(PathBuf, Verdict)>,
}

/// Bytes at an offset into the file.
type Part = (usize, &'static [u8]);

/// One way a format starts. A weak one, two bytes or so, can turn up by
/// chance: it vouches for a file named as its format, never accuses another.
struct Signature {
    parts: &'static [Part],
    strong: bool,
}

/// A format told by its signature, and the names it goes by. Strict ones
/// always carry a signature, so one without it, looking neither encrypted nor
/// like text, is still not what it says; formats that may start otherwise are
/// judged only by another format found inside.
struct Format {
    name: &'static str,
    extensions: &'static [&'static str],
    signatures: &'static [Signature],
    strict: bool,
}

const fn strong(parts: &'static [Part]) -> Signature {
    Signature { parts, strong: true }
}

const fn weak(parts: &'static [Part]) -> Signature {
    Signature { parts, strong: false }
}

/// A zip by another name: Office and OpenDocument files, Java and Android
/// packages, e-books, comic books, extensions and the rest.
const ZIP_EXTENSIONS: &[&str] = &[
    "zip", "jar", "war", "ear", "apk", "aab", "xpi", "whl", "nupkg", "vsix", "ipa", "appx", "msix", "docx", "xlsx", "pptx", "docm", "xlsm", "pptm", "odt", "ods", "odp", "odg", "epub", "cbz", "kmz", "3mf",
];

const FORMATS: &[Format] = &[
    Format {
        name: "PNG",
        extensions: &["png", "apng"],
        signatures: &[strong(&[(0, b"\x89PNG\r\n\x1a\n")])],
        strict: true,
    },
    Format {
        name: "JPEG",
        extensions: &["jpg", "jpeg", "jpe", "jfif"],
        signatures: &[strong(&[(0, b"\xff\xd8\xff")])],
        strict: true,
    },
    Format {
        name: "GIF",
        extensions: &["gif"],
        signatures: &[strong(&[(0, b"GIF87a")]), strong(&[(0, b"GIF89a")])],
        strict: true,
    },
    Format {
        name: "WebP",
        extensions: &["webp"],
        signatures: &[strong(&[(0, b"RIFF"), (8, b"WEBP")])],
        strict: true,
    },
    Format {
        name: "BMP",
        extensions: &["bmp", "dib"],
        signatures: &[weak(&[(0, b"BM")])],
        strict: true,
    },
    Format {
        name: "ICO",
        extensions: &["ico", "cur"],
        signatures: &[weak(&[(0, b"\0\0\x01\0")]), weak(&[(0, b"\0\0\x02\0")])],
        strict: false,
    },
    // Camera raw files from Nikon, Canon, Sony, Pentax and Adobe are TIFF inside.
    Format {
        name: "TIFF",
        extensions: &["tif", "tiff", "dng", "nef", "cr2", "arw", "pef"],
        signatures: &[strong(&[(0, b"II*\0")]), strong(&[(0, b"MM\0*")])],
        strict: true,
    },
    Format {
        name: "PSD",
        extensions: &["psd"],
        signatures: &[strong(&[(0, b"8BPS")])],
        strict: true,
    },
    // Illustrator files are PDF, older ones PostScript.
    Format {
        name: "PDF",
        extensions: &["pdf", "ai"],
        signatures: &[strong(&[(0, b"%PDF-")])],
        strict: true,
    },
    Format {
        name: "PostScript",
        extensions: &["ps", "eps", "ai"],
        signatures: &[strong(&[(0, b"%!PS")]), strong(&[(0, b"\xc5\xd0\xd3\xc6")])],
        strict: true,
    },
    Format {
        name: "ZIP",
        extensions: ZIP_EXTENSIONS,
        signatures: &[strong(&[(0, b"PK\x03\x04")]), strong(&[(0, b"PK\x05\x06")]), strong(&[(0, b"PK\x07\x08")])],
        strict: true,
    },
    Format {
        name: "gzip",
        extensions: &["gz", "tgz", "svgz"],
        signatures: &[strong(&[(0, b"\x1f\x8b")])],
        strict: true,
    },
    Format {
        name: "bzip2",
        extensions: &["bz2", "tbz", "tbz2"],
        signatures: &[strong(&[(0, b"BZh")])],
        strict: true,
    },
    Format {
        name: "xz",
        extensions: &["xz", "txz"],
        signatures: &[strong(&[(0, b"\xfd7zXZ\0")])],
        strict: true,
    },
    Format {
        name: "Zstandard",
        extensions: &["zst", "tzst"],
        signatures: &[strong(&[(0, b"\x28\xb5\x2f\xfd")])],
        strict: true,
    },
    Format {
        name: "7z",
        extensions: &["7z"],
        signatures: &[strong(&[(0, b"7z\xbc\xaf\x27\x1c")])],
        strict: true,
    },
    Format {
        name: "RAR",
        extensions: &["rar", "cbr"],
        signatures: &[strong(&[(0, b"Rar!\x1a\x07")])],
        strict: true,
    },
    // Old tars, before POSIX, have no mark at all.
    Format {
        name: "tar",
        extensions: &["tar"],
        signatures: &[strong(&[(257, b"ustar")])],
        strict: false,
    },
    Format {
        name: "ar",
        extensions: &["deb", "ar", "a"],
        signatures: &[strong(&[(0, b"!<arch>\n")])],
        strict: true,
    },
    // UDF-only discs carry another mark at the same place.
    Format {
        name: "ISO",
        extensions: &["iso"],
        signatures: &[strong(&[(0x8001, b"CD001")]), strong(&[(0x8001, b"BEA01")])],
        strict: false,
    },
    Format {
        name: "FLAC",
        extensions: &["flac"],
        signatures: &[strong(&[(0, b"fLaC")])],
        strict: true,
    },
    Format {
        name: "Ogg",
        extensions: &["ogg", "oga", "ogv", "opus", "spx"],
        signatures: &[strong(&[(0, b"OggS")])],
        strict: true,
    },
    Format {
        name: "WAV",
        extensions: &["wav"],
        signatures: &[strong(&[(0, b"RIFF"), (8, b"WAVE")])],
        strict: true,
    },
    Format {
        name: "AVI",
        extensions: &["avi"],
        signatures: &[strong(&[(0, b"RIFF"), (8, b"AVI ")])],
        strict: true,
    },
    // A tag, or straight into a frame; some begin with junk before the first.
    Format {
        name: "MP3",
        extensions: &["mp3"],
        signatures: &[strong(&[(0, b"ID3")]), weak(&[(0, b"\xff\xfb")]), weak(&[(0, b"\xff\xf3")]), weak(&[(0, b"\xff\xf2")])],
        strict: false,
    },
    // ISO media: a file type box, or in old QuickTime files a movie box first.
    Format {
        name: "MP4",
        extensions: &["mp4", "m4a", "m4v", "m4b", "mov", "3gp", "heic", "heif", "avif"],
        signatures: &[strong(&[(4, b"ftyp")]), strong(&[(4, b"moov")]), strong(&[(4, b"mdat")]), weak(&[(4, b"wide")]), weak(&[(4, b"free")])],
        strict: false,
    },
    Format {
        name: "Matroska",
        extensions: &["mkv", "mka", "webm"],
        signatures: &[strong(&[(0, b"\x1a\x45\xdf\xa3")])],
        strict: true,
    },
    Format {
        name: "SQLite",
        extensions: &["sqlite", "sqlite3"],
        signatures: &[strong(&[(0, b"SQLite format 3\0")])],
        strict: true,
    },
    // Word, Excel and PowerPoint before 2007, Outlook messages, installers.
    Format {
        name: "OLE",
        extensions: &["doc", "xls", "ppt", "msg", "msi"],
        signatures: &[strong(&[(0, b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1")])],
        strict: true,
    },
    Format {
        name: "ELF",
        extensions: &["so", "elf"],
        signatures: &[strong(&[(0, b"\x7fELF")])],
        strict: false,
    },
    // Windows programs: told by their PE header below, as two letters alone
    // would turn up in text.
    Format {
        name: "EXE",
        extensions: &["exe", "dll", "sys", "scr", "com"],
        signatures: &[weak(&[(0, b"MZ")])],
        strict: false,
    },
    Format {
        name: "WebAssembly",
        extensions: &["wasm"],
        signatures: &[strong(&[(0, b"\0asm")])],
        strict: true,
    },
    Format {
        name: "age",
        extensions: &["age"],
        signatures: &[strong(&[(0, b"age-encryption.org/v1")]), strong(&[(0, b"-----BEGIN AGE ENCRYPTED FILE-----")])],
        strict: true,
    },
];

/// Names promising text: prose, data, markup and source code.
const TEXT_EXTENSIONS: &[&str] = &[
    "txt", "text", "md", "markdown", "rst", "adoc", "org", "csv", "tsv", "json", "jsonl", "ndjson", "yaml", "yml", "toml", "ini", "cfg", "conf", "log", "xml", "html", "htm", "xhtml", "css", "scss", "js", "mjs", "cjs", "ts", "tsx", "jsx", "rs", "py", "rb",
    "go", "c", "h", "cpp", "hpp", "cc", "cs", "java", "kt", "swift", "sh", "bash", "zsh", "fish", "ps1", "bat", "sql", "svg", "tex", "srt", "vtt", "lua", "pl", "php", "r", "scala", "hs", "el", "vim", "diff", "patch",
];

/// Names that promise bytes looking random: encrypted on purpose.
const ENCRYPTED_EXTENSIONS: &[&str] = &["gpg", "pgp", "asc", "enc", "kdbx"];

/// What a name promises.
enum Promise {
    Text,
    Formats(Vec<&'static Format>),
    /// Encrypted on purpose, or nothing known.
    Nothing,
}

fn promise(extension: &str) -> Promise {
    if TEXT_EXTENSIONS.contains(&extension) {
        return Promise::Text;
    }
    let formats: Vec<&'static Format> = FORMATS.iter().filter(|format| format.extensions.contains(&extension)).collect();
    if formats.is_empty() { Promise::Nothing } else { Promise::Formats(formats) }
}

/// The format the bytes start as, and whether its signature is strong.
fn sniff(sample: &[u8]) -> Option<(&'static Format, bool)> {
    let mut weakly = None;
    for format in FORMATS {
        for signature in format.signatures {
            let matches = signature.parts.iter().all(|&(at, bytes)| sample.get(at..at + bytes.len()) == Some(bytes));
            if !matches {
                continue;
            }
            // MZ with the PE header it points to is a Windows program for sure.
            if signature.strong || (format.name == "EXE" && is_pe(sample)) {
                return Some((format, true));
            }
            weakly = weakly.or(Some((format, false)));
        }
    }
    weakly
}

/// An MZ header pointing at a PE one, as every Windows program has.
fn is_pe(sample: &[u8]) -> bool {
    let Some(offset) = sample.get(0x3c..0x40) else { return false };
    let offset = u32::from_le_bytes([offset[0], offset[1], offset[2], offset[3]]) as usize;
    offset.checked_add(4).and_then(|end| sample.get(offset..end)) == Some(b"PE\0\0")
}

/// Whether the bytes read as text: UTF-8 - perhaps cut mid-character at the
/// end of the sample - with no NULs and few control characters, or UTF-16
/// with its byte order mark.
fn is_text(sample: &[u8]) -> bool {
    if sample.starts_with(b"\xff\xfe") || sample.starts_with(b"\xfe\xff") {
        return true;
    }
    let valid = match std::str::from_utf8(sample) {
        Ok(text) => text,
        // Cut short by the sample, not wrong.
        Err(error) if error.error_len().is_none() => std::str::from_utf8(&sample[..error.valid_up_to()]).unwrap_or_default(),
        Err(_) => return false,
    };
    let controls = valid.chars().filter(|&character| character.is_control() && !matches!(character, '\t' | '\n' | '\r' | '\x0c' | '\x1b')).count();
    !valid.contains('\0') && controls * 100 <= valid.len()
}

/// Text that is a web page: what a server sends in place of a missing file.
fn is_html(sample: &[u8]) -> bool {
    let start: Vec<u8> = sample.iter().skip_while(|byte| byte.is_ascii_whitespace() || **byte >= 0x80).take(14).map(u8::to_ascii_lowercase).collect();
    start.starts_with(b"<!doctype html") || start.starts_with(b"<html")
}

/// Shannon entropy of the bytes, in bits per byte: 8 for random.
fn entropy(sample: &[u8]) -> f64 {
    let mut counts = [0u32; 256];
    for &byte in sample {
        counts[usize::from(byte)] += 1;
    }
    let total = sample.len() as f64;
    counts.iter().filter(|&&count| count > 0).map(|&count| f64::from(count) / total).map(|share| -share * share.log2()).sum()
}

fn scrambled(sample: &[u8]) -> bool {
    sample.len() >= ENTROPY_SAMPLE && entropy(sample) >= SCRAMBLED_ENTROPY
}

/// The verdict on a file named `name`, from the first bytes read of it; None
/// when it is what it says, or nothing can be said.
pub fn judge(name: &str, sample: &[u8]) -> Option<Verdict> {
    if sample.is_empty() {
        return None;
    }
    // A leading dot hides a file rather than starting an extension.
    let lower = name.to_lowercase();
    let lower = lower.trim_start_matches('.');
    let dots = lower.matches('.').count();
    let mut names = lower.rsplit('.');
    let extension = names.next().filter(|_| dots > 0)?;
    let sniffed = sniff(sample);
    let other = |formats: &[&Format]| sniffed.filter(|&(format, strong)| strong && !formats.iter().any(|&expected| std::ptr::eq(expected, format)));
    match promise(extension) {
        Promise::Text => {
            if is_text(sample) {
                return None;
            }
            if let Some((format, _)) = other(&[]) {
                return Some(Verdict::Disguised {
                    found: Found::Format(format.name),
                    named: extension.to_string(),
                });
            }
            scrambled(sample).then(|| Verdict::Scrambled { named: extension.to_string() })
        }
        Promise::Formats(formats) => {
            if let Some((format, _)) = other(&formats) {
                return Some(Verdict::Disguised {
                    found: Found::Format(format.name),
                    named: extension.to_string(),
                });
            }
            if sniffed.is_some_and(|(format, _)| formats.iter().any(|&expected| std::ptr::eq(expected, format))) {
                return None;
            }
            if !formats.iter().all(|format| format.strict) {
                return None;
            }
            if is_text(sample) {
                let found = if is_html(sample) { Found::Html } else { Found::Text };
                return Some(Verdict::Disguised { found, named: extension.to_string() });
            }
            if scrambled(sample) {
                return Some(Verdict::Scrambled { named: extension.to_string() });
            }
            Some(Verdict::Unsigned { format: formats[0].name })
        }
        // An unknown name after a known one - photo.jpg.locked - on bytes that
        // look encrypted and are not any format: what ransomware leaves.
        Promise::Nothing => {
            if ENCRYPTED_EXTENSIONS.contains(&extension) || sniffed.is_some_and(|(_, strong)| strong) {
                return None;
            }
            let inner = names.next().filter(|_| dots > 1)?;
            if matches!(promise(inner), Promise::Nothing) || is_text(sample) || !scrambled(sample) {
                return None;
            }
            Some(Verdict::Scrambled { named: format!("{inner}.{extension}") })
        }
    }
}

impl AppState {
    /// Alt+Shift+I: hunt the selection, or the whole active directory, as a
    /// job.
    pub fn hunt_impostors(&mut self) {
        let side = self.active_side;
        if self.refuse_in_archive(side) {
            return;
        }
        let base = self.panel_dir(side);
        let panel = self.panel(side);
        let sources: Vec<PathBuf> = if panel.selected.is_empty() {
            vec![base.clone()]
        } else {
            panel.children.iter().filter(|item| panel.selected.contains(&item.name_os)).map(|item| item.path_in(&panel.dir)).collect()
        };
        self.start_job(TransferKind::Impostors, Clashes::Ask, move |progress| run_impostors(sources, base, progress));
    }

    /// The results, in the active panel, cursor on the first, each verdict
    /// kept for the detail lines.
    pub(super) fn feed_impostors(&mut self, found: Impostors) {
        let Impostors { base, found } = found;
        let feed: Vec<(PathBuf, bool)> = found.iter().filter_map(|(path, _)| path.strip_prefix(&base).ok()).map(|path| (path.to_path_buf(), false)).collect();
        let Some((first, _)) = feed.first() else {
            self.find_note = Some(t!("No impostors here").to_string());
            return;
        };
        let first = first.clone().into_os_string();
        self.impostors = found.into_iter().collect();
        let side = self.active_side;
        let panel = self.panel_mut(side);
        panel.flat = Some(Flat {
            dir: base.clone(),
            feed: Some(Arc::new(feed)),
            kind: FeedKind::Impostors,
        });
        panel.selected.clear();
        if self.panel_dir(side) == base {
            self.reload_panel(side, Some(&first));
        } else {
            self.open_dir(side, base, Some(&first));
        }
    }

    /// What the hunt found the file at `path` to be, while a panel shows the
    /// hunt's results.
    pub fn impostor_verdict(&self, path: &Path) -> Option<&Verdict> {
        let hunting = [Side::Left, Side::Right].into_iter().any(|side| self.flat(side).is_some_and(|flat| flat.kind == FeedKind::Impostors));
        if hunting { self.impostors.get(path) } else { None }
    }
}

/// The first IMPOSTOR_SAMPLE bytes of a file.
fn sample_of(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut sample = Vec::new();
    std::fs::File::open(path)?.take(IMPOSTOR_SAMPLE).read_to_end(&mut sample)?;
    Ok(sample)
}

/// The worker behind Alt+Shift+I: every regular file under `sources` judged
/// by its first bytes, the most alarming first. Progress names each file
/// read; unreadable ones are reported at the end.
fn run_impostors(sources: Vec<PathBuf>, base: PathBuf, mut progress: JobProgress<'_>) {
    let mut found: Vec<(PathBuf, Verdict)> = Vec::new();
    let mut seen = HashSet::new();
    let mut stack = sources;
    while let Some(path) = stack.pop() {
        let Ok(metadata) = path.symlink_metadata() else { continue };
        if metadata.is_dir() {
            if !progress.step(Step::Starting(&path)) {
                return progress.finish(Ok(Transfer::Cancelled));
            }
            match std::fs::read_dir(&path) {
                Ok(entries) => stack.extend(entries.flatten().map(|entry| entry.path())),
                Err(_) => {
                    let _ = progress.updates.send(JobUpdate::Skipped);
                }
            }
        } else if metadata.is_file() && metadata.len() > 0 && first_name(&metadata, &mut seen) {
            if !progress.step(Step::Starting(&path)) {
                return progress.finish(Ok(Transfer::Cancelled));
            }
            let Some(name) = path.file_name() else { continue };
            match sample_of(&path) {
                Ok(sample) => {
                    if let Some(verdict) = judge(&name.to_string_lossy(), &sample) {
                        found.push((path, verdict));
                    }
                }
                Err(_) => {
                    let _ = progress.updates.send(JobUpdate::Skipped);
                }
            }
        }
    }
    found.sort_by(|(one, verdict), (other, theirs)| verdict.rank().cmp(&theirs.rank()).then_with(|| one.cmp(other)));
    let _ = progress.updates.send(JobUpdate::Impostors(Impostors { base, found }));
    progress.finish(Ok(Transfer::Done));
}
