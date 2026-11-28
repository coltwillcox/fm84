//! Checksums for Alt+H: computed for the selection, written and read as
//! sha256sum and md5sum do, and verified.

use crate::fs_ops::{Progress, Step};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Algorithm {
    Sha256,
    Sha512,
    Md5,
}

impl Algorithm {
    /// In Tab order.
    pub const ALL: [Algorithm; 3] = [Algorithm::Sha256, Algorithm::Sha512, Algorithm::Md5];

    pub fn name(self) -> &'static str {
        match self {
            Algorithm::Sha256 => "SHA-256",
            Algorithm::Sha512 => "SHA-512",
            Algorithm::Md5 => "MD5",
        }
    }

    /// Its name in a BSD-style line: `SHA256 (file) = ...`.
    fn tag(self) -> &'static str {
        match self {
            Algorithm::Sha256 => "SHA256",
            Algorithm::Sha512 => "SHA512",
            Algorithm::Md5 => "MD5",
        }
    }

    /// The file written for several files, as GNU names it.
    pub fn sums_file(self) -> &'static str {
        match self {
            Algorithm::Sha256 => "SHA256SUMS",
            Algorithm::Sha512 => "SHA512SUMS",
            Algorithm::Md5 => "MD5SUMS",
        }
    }

    /// And the ending of one written for a single file.
    pub fn extension(self) -> &'static str {
        match self {
            Algorithm::Sha256 => ".sha256",
            Algorithm::Sha512 => ".sha512",
            Algorithm::Md5 => ".md5",
        }
    }

    /// Its index in ALL, and in a file's computed checksums.
    fn index(self) -> usize {
        Algorithm::ALL.iter().position(|&algorithm| algorithm == self).unwrap_or(0)
    }

    /// The next in ALL, wrapping; or the previous.
    pub fn step(self, forward: bool) -> Self {
        let count = Algorithm::ALL.len();
        Algorithm::ALL[(self.index() + if forward { 1 } else { count - 1 }) % count]
    }

    /// The algorithm a checksum of this many hex digits belongs to.
    fn by_length(digits: usize) -> Option<Self> {
        Algorithm::ALL.into_iter().find(|algorithm| algorithm.hasher().digits() == digits)
    }

    fn hasher(self) -> Hasher {
        use md5::Digest;
        match self {
            Algorithm::Sha256 => Hasher::Sha256(sha2::Sha256::new()),
            Algorithm::Sha512 => Hasher::Sha512(sha2::Sha512::new()),
            Algorithm::Md5 => Hasher::Md5(md5::Md5::new()),
        }
    }
}

enum Hasher {
    Sha256(sha2::Sha256),
    Sha512(sha2::Sha512),
    Md5(md5::Md5),
}

impl Hasher {
    fn update(&mut self, bytes: &[u8]) {
        use md5::Digest;
        match self {
            Hasher::Sha256(hasher) => hasher.update(bytes),
            Hasher::Sha512(hasher) => hasher.update(bytes),
            Hasher::Md5(hasher) => hasher.update(bytes),
        }
    }

    fn hex(self) -> String {
        use md5::Digest;
        let bytes: Vec<u8> = match self {
            Hasher::Sha256(hasher) => hasher.finalize().to_vec(),
            Hasher::Sha512(hasher) => hasher.finalize().to_vec(),
            Hasher::Md5(hasher) => hasher.finalize().to_vec(),
        };
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn digits(&self) -> usize {
        match self {
            Hasher::Sha256(_) => 64,
            Hasher::Sha512(_) => 128,
            Hasher::Md5(_) => 32,
        }
    }
}

/// A file's checksums in every algorithm, in ALL's order.
pub type Sums = [String; 3];

/// A file's checksum, its bytes counted onto the bar as read. None when the bar
/// says stop. Pipes and devices are refused: they could block forever or never
/// end.
pub fn hash_file(path: &Path, algorithm: Algorithm, report: &mut dyn Progress) -> io::Result<Option<String>> {
    Ok(hash_with(path, &[algorithm], report)?.map(|mut hexes| hexes.remove(0)))
}

/// A file's checksums in all algorithms at once, reading it once, so switching
/// between them is instant.
pub fn hash_all(path: &Path, report: &mut dyn Progress) -> io::Result<Option<Sums>> {
    Ok(hash_with(path, &Algorithm::ALL, report)?.map(|hexes| hexes.try_into().expect("one for each")))
}

fn hash_with(path: &Path, algorithms: &[Algorithm], report: &mut dyn Progress) -> io::Result<Option<Vec<String>>> {
    if !crate::fs_ops::is_regular_file(path) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, t!("Not a regular file")));
    }
    let mut file = std::fs::File::open(path)?;
    let mut hashers: Vec<Hasher> = algorithms.iter().map(|algorithm| algorithm.hasher()).collect();
    let mut chunk = vec![0; 256 * 1024];
    loop {
        let read = match file.read(&mut chunk) {
            Ok(0) => return Ok(Some(hashers.into_iter().map(Hasher::hex).collect())),
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        for hasher in &mut hashers {
            hasher.update(&chunk[..read]);
        }
        if !report.step(Step::Advanced(read as u64)) {
            return Ok(None);
        }
    }
}

/// A file to checksum: its path, and its listed name - relative to the panel's
/// directory, as sha256sum run there would list it.
pub struct Target {
    pub path: PathBuf,
    pub name: PathBuf,
    pub size: u64,
}

/// The files in the selection, directories recursively. Links to files are
/// followed, as sha256sum does; links to directories are not, so a link to an
/// ancestor cannot loop forever. An unreadable directory is listed itself, to
/// report it.
pub fn targets(sources: &[(PathBuf, bool)], base: &Path) -> (Vec<Target>, Vec<(PathBuf, String)>) {
    let (mut found, mut unreadable) = (Vec::new(), Vec::new());
    let name_of = |path: &Path| path.strip_prefix(base).map_or_else(|_| path.to_path_buf(), Path::to_path_buf);
    let mut stack: Vec<PathBuf> = sources.iter().map(|(path, _)| path.clone()).collect();
    stack.reverse();
    while let Some(path) = stack.pop() {
        let Ok(own) = path.symlink_metadata() else {
            unreadable.push((name_of(&path), t!("Gone").to_string()));
            continue;
        };
        if own.is_dir() {
            match std::fs::read_dir(&path) {
                Ok(entries) => {
                    let mut inside: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
                    inside.sort();
                    stack.extend(inside.into_iter().rev());
                }
                Err(error) => unreadable.push((name_of(&path), error.to_string())),
            }
        } else if let Some(followed) = std::fs::metadata(&path).ok().filter(|metadata| metadata.is_file()) {
            found.push(Target {
                name: name_of(&path),
                size: followed.len(),
                path,
            });
        } else if !own.file_type().is_symlink() {
            unreadable.push((name_of(&path), t!("Not a regular file").to_string()));
        }
    }
    (found, unreadable)
}

/// One checksum file line as sha256sum writes it: checksum, two spaces, name. A
/// name with a newline, carriage return or backslash is escaped as coreutils
/// does, and the line prefixed with a backslash to say so.
pub fn sums_line(hex: &str, name: &Path) -> Vec<u8> {
    let bytes = name.as_os_str().as_encoded_bytes();
    let escape = bytes.iter().any(|&byte| matches!(byte, b'\n' | b'\r' | b'\\'));
    let mut line = Vec::with_capacity(hex.len() + bytes.len() + 4);
    if escape {
        line.push(b'\\');
    }
    line.extend_from_slice(hex.as_bytes());
    line.extend_from_slice(b"  ");
    for &byte in bytes {
        match byte {
            b'\n' if escape => line.extend_from_slice(b"\\n"),
            b'\r' if escape => line.extend_from_slice(b"\\r"),
            b'\\' if escape => line.extend_from_slice(b"\\\\"),
            _ => line.push(byte),
        }
    }
    line.push(b'\n');
    line
}

/// A checksum a file claims another should have.
#[derive(Debug, PartialEq, Eq)]
pub struct Expected {
    pub name: PathBuf,
    pub hex: String,
    pub algorithm: Algorithm,
}

/// A checksum file's contents, as sha256sum or md5sum write them (`hex  name`,
/// or `hex *name` for binary mode) or as BSD tools do (`SHA256 (name) = hex`).
/// The algorithm is inferred from each checksum's length. Blank lines and `#`
/// comments are skipped; the count is of other lines that could not be parsed.
pub fn parse_sums(text: &[u8]) -> (Vec<Expected>, usize) {
    let (mut expected, mut not_understood) = (Vec::new(), 0);
    // A byte order mark, as Windows editors save, is not part of the first
    // line.
    let text = text.strip_prefix("\u{feff}".as_bytes()).unwrap_or(text);
    for line in text.split(|&byte| byte == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.iter().all(u8::is_ascii_whitespace) || line.starts_with(b"#") {
            continue;
        }
        match parse_bsd(line).or_else(|| parse_gnu(line)) {
            Some(found) => expected.push(found),
            None => not_understood += 1,
        }
    }
    (expected, not_understood)
}

fn checksum(hex: &[u8]) -> Option<(String, Algorithm)> {
    let algorithm = Algorithm::by_length(hex.len())?;
    hex.iter().all(u8::is_ascii_hexdigit).then(|| (String::from_utf8_lossy(hex).to_lowercase(), algorithm))
}

fn parse_gnu(line: &[u8]) -> Option<Expected> {
    let (escaped, line) = match line.strip_prefix(b"\\") {
        Some(rest) => (true, rest),
        None => (false, line),
    };
    let space = line.iter().position(|&byte| byte == b' ')?;
    let (hex, algorithm) = checksum(&line[..space])?;
    // One more space, or a star for binary mode.
    let name = line.get(space + 1..).filter(|rest| matches!(rest.first(), Some(b' ' | b'*')))?.get(1..)?;
    if name.is_empty() {
        return None;
    }
    let name = if escaped { unescape(name)? } else { name.to_vec() };
    Some(Expected { name: path_from_bytes(name), hex, algorithm })
}

/// `TAG (name) = hex`, prefixed with a backslash like the other form when the
/// name is escaped.
fn parse_bsd(line: &[u8]) -> Option<Expected> {
    let (escaped, line) = match line.strip_prefix(b"\\") {
        Some(rest) => (true, rest),
        None => (false, line),
    };
    let algorithm = Algorithm::ALL.into_iter().find(|algorithm| line.starts_with(format!("{} (", algorithm.tag()).as_bytes()))?;
    let rest = &line[algorithm.tag().len() + 2..];
    let split = rest.windows(4).rposition(|window| window == b") = ")?;
    let (hex, found) = checksum(&rest[split + 4..])?;
    if found != algorithm {
        return None;
    }
    let name = if escaped { unescape(&rest[..split])? } else { rest[..split].to_vec() };
    Some(Expected { name: path_from_bytes(name), hex, algorithm })
}

/// Unescape `\n`, `\r` and `\\`; anything else after a backslash is not
/// something sha256sum writes.
fn unescape(name: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(name.len());
    let mut bytes = name.iter();
    while let Some(&byte) = bytes.next() {
        if byte != b'\\' {
            out.push(byte);
            continue;
        }
        match bytes.next()? {
            b'n' => out.push(b'\n'),
            b'r' => out.push(b'\r'),
            b'\\' => out.push(b'\\'),
            _ => return None,
        }
    }
    Some(out)
}

#[cfg(unix)]
fn path_from_bytes(bytes: Vec<u8>) -> PathBuf {
    use std::os::unix::ffi::OsStringExt;
    PathBuf::from(std::ffi::OsString::from_vec(bytes))
}

#[cfg(not(unix))]
fn path_from_bytes(bytes: Vec<u8>) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(&bytes).into_owned())
}

/// Whether a file is a checksum file, by name: what Alt+H verifies instead of
/// checksumming.
pub fn is_sums_file(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let endings = [".md5", ".sha256", ".sha512", ".md5sum", ".sha256sum", ".sha512sum"];
    endings.iter().any(|ending| name.ends_with(ending)) || ["md5sums", "sha256sums", "sha512sums"].contains(&name.as_str())
}

/// How one file fared against a checksum file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Check {
    Ok,
    Failed,
    Missing,
    Unreadable(String),
}

/// Alt+H's results, for the popup.
#[derive(Debug)]
pub enum Report {
    /// Computed: each name with its checksums or the reason it has none, and
    /// the algorithm shown.
    Computed { algorithm: Algorithm, base: PathBuf, sums: Vec<(PathBuf, Result<Sums, String>)> },
    /// Verified against `file`: each name with its result.
    Checked { file: PathBuf, results: Vec<(PathBuf, Algorithm, Check)>, not_understood: usize },
}

impl Report {
    /// The algorithm shown, for computed checksums.
    pub fn shown(&self) -> Option<Algorithm> {
        match self {
            Report::Computed { algorithm, .. } => Some(*algorithm),
            Report::Checked { .. } => None,
        }
    }

    /// Show the next or previous algorithm's checksums.
    pub fn step(&mut self, forward: bool) {
        if let Report::Computed { algorithm, .. } = self {
            *algorithm = algorithm.step(forward);
        }
    }

    /// The lines shown and copied: checksum file lines for computed results,
    /// and failures first for verified ones.
    pub fn lines(&self) -> Vec<String> {
        match self {
            Report::Computed { algorithm, sums, .. } => sums
                .iter()
                .map(|(name, sum)| match sum {
                    Ok(hexes) => format!("{}  {}", hexes[algorithm.index()], name.display()),
                    Err(error) => format!("{}  {}: {error}", "-".repeat(8), name.display()),
                })
                .collect(),
            Report::Checked { results, .. } => {
                let rank = |check: &Check| match check {
                    Check::Failed => 0,
                    Check::Missing => 1,
                    Check::Unreadable(_) => 2,
                    Check::Ok => 3,
                };
                let mut ordered: Vec<&(PathBuf, Algorithm, Check)> = results.iter().collect();
                ordered.sort_by_key(|(_, _, check)| rank(check));
                ordered
                    .into_iter()
                    .map(|(name, _, check)| match check {
                        Check::Ok => format!("OK       {}", name.display()),
                        Check::Failed => format!("FAILED   {}", name.display()),
                        Check::Missing => format!("missing  {}", name.display()),
                        Check::Unreadable(error) => format!("unread   {}: {error}", name.display()),
                    })
                    .collect()
            }
        }
    }

    /// A one-line summary, above the rest.
    pub fn summary(&self) -> String {
        match self {
            Report::Computed { sums, .. } => {
                let failed = sums.iter().filter(|(_, sum)| sum.is_err()).count();
                let count = sums.len();
                if failed == 0 {
                    tn!(count, "{count} file", "{count} files", count)
                } else {
                    tn!(count, "{count} file, {failed} could not be read", "{count} files, {failed} could not be read", count, failed)
                }
            }
            Report::Checked { results, not_understood, .. } => {
                let count = |wanted: fn(&Check) -> bool| results.iter().filter(|(_, _, check)| wanted(check)).count();
                let mut parts = vec![t!("{count} OK", count = count(|check| *check == Check::Ok))];
                let (failed, missing, unreadable) = (count(|check| *check == Check::Failed), count(|check| *check == Check::Missing), count(|check| matches!(check, Check::Unreadable(_))));
                if failed > 0 {
                    parts.push(t!("{count} FAILED", count = failed));
                }
                if missing > 0 {
                    parts.push(t!("{count} missing", count = missing));
                }
                if unreadable > 0 {
                    parts.push(t!("{count} could not be read", count = unreadable));
                }
                if *not_understood > 0 {
                    let count = *not_understood;
                    parts.push(tn!(count, "{count} line not understood", "{count} lines not understood", count));
                }
                parts.join(", ")
            }
        }
    }

    /// What C copies: for a single computed checksum, just the checksum - to
    /// paste and compare elsewhere - otherwise every line.
    pub fn to_copy(&self) -> String {
        match self {
            Report::Computed { algorithm, sums, .. } if sums.len() == 1 => sums[0].1.as_ref().map(|hexes| hexes[algorithm.index()].clone()).unwrap_or_default(),
            _ => self.lines().join("\n"),
        }
    }

    /// The checksum file Enter writes, and its name: the file's own name plus
    /// the ending for one file, the GNU name for more. Unreadable files are
    /// left out.
    pub fn sums_file(&self) -> Option<(PathBuf, Vec<u8>)> {
        let Report::Computed { algorithm, base, sums, .. } = self else {
            return None;
        };
        let written: Vec<(&PathBuf, &String)> = sums.iter().filter_map(|(name, sum)| sum.as_ref().ok().map(|hexes| (name, &hexes[algorithm.index()]))).collect();
        // The file's own name, in its own bytes, plus the ending.
        let name = match &written[..] {
            [] => return None,
            [(single, _)] => {
                let mut name = single.file_name()?.to_os_string();
                name.push(algorithm.extension());
                name
            }
            _ => std::ffi::OsString::from(algorithm.sums_file()),
        };
        let text = written.into_iter().flat_map(|(name, hex)| sums_line(hex, name)).collect();
        Some((base.join(name), text))
    }
}

/// Compute every checksum of each target. None when cancelled.
pub fn compute(targets: &[Target], report: &mut dyn Progress) -> Option<Vec<(PathBuf, Result<Sums, String>)>> {
    let mut sums = Vec::with_capacity(targets.len());
    for target in targets {
        if !report.step(Step::Starting(&target.path)) {
            return None;
        }
        sums.push((target.name.clone(), hash_all(&target.path, report).transpose()?.map_err(|error| error.to_string())));
    }
    Some(sums)
}

/// Verify `expected` against the files, each relative to `base`, the checksum
/// file's directory. None when cancelled.
pub fn check(expected: &[Expected], base: &Path, report: &mut dyn Progress) -> Option<Vec<(PathBuf, Algorithm, Check)>> {
    let mut results = Vec::with_capacity(expected.len());
    for line in expected {
        let path = base.join(&line.name);
        if !report.step(Step::Starting(&path)) {
            return None;
        }
        let check = if crate::fs_ops::path_exists(&path) {
            match hash_file(&path, line.algorithm, report) {
                Ok(Some(hex)) => {
                    if hex == line.hex {
                        Check::Ok
                    } else {
                        Check::Failed
                    }
                }
                Ok(None) => return None,
                Err(error) => Check::Unreadable(error.to_string()),
            }
        } else {
            Check::Missing
        };
        results.push((line.name.clone(), line.algorithm, check));
    }
    Some(results)
}

#[cfg(test)]
mod tests;
