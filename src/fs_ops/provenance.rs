//! Where a download came from: what the browser kept on the file, or, failing
//! that, what it kept in its history.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

/// Where a download came from. Browsers mark the file itself: in extended
/// attributes on Linux and macOS, in a stream beside it on Windows. Firefox and
/// its kin - Zen, LibreWolf - mark nothing on Linux, and keep it only in their
/// history, which is asked when the file says nothing.
pub fn download_origin(path: &Path) -> Option<String> {
    from_file(path).or_else(|| from_history(path))
}

/// The address itself when it is one to go back to. A blob: or data: one lived
/// only in the browser's tab.
fn usable(url: &str) -> Option<String> {
    let url = url.trim();
    (!url.is_empty() && !url.starts_with("blob:") && !url.starts_with("data:")).then(|| url.to_string())
}

/// The address, or the page it was taken from when the address was a tab's
/// own.
fn address_or_page(address: Option<&str>, page: Option<&str>) -> Option<String> {
    address.and_then(usable).or_else(|| page.and_then(usable))
}

/// Linux: user.xdg.origin.url, as Chromium and its kin, wget --xattr and curl
/// --xattr write it, and the page in user.xdg.referrer.url.
#[cfg(target_os = "linux")]
fn from_file(path: &Path) -> Option<String> {
    let text = |name| read_xattr(path, name).map(|value| String::from_utf8_lossy(&value).into_owned());
    address_or_page(text("user.xdg.origin.url").as_deref(), text("user.xdg.referrer.url").as_deref())
}

/// macOS: com.apple.metadata:kMDItemWhereFroms - Finder's "Where from" -
/// written by Safari, Chrome and Firefox alike: a plist list of the address,
/// then the page.
#[cfg(target_os = "macos")]
fn from_file(path: &Path) -> Option<String> {
    let froms = plist_strings(&read_xattr(path, "com.apple.metadata:kMDItemWhereFroms")?);
    address_or_page(froms.first().map(String::as_str), froms.get(1).map(String::as_str))
}

/// Windows: the Zone.Identifier stream every browser writes beside a
/// download, the mark that has Windows warn before it is opened. NTFS keeps
/// it; a FAT stick does not.
#[cfg(windows)]
fn from_file(path: &Path) -> Option<String> {
    let mut stream = path.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    zone_address(&fs::read(PathBuf::from(stream)).ok()?)
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn from_file(_path: &Path) -> Option<String> {
    None
}

/// An extended attribute longer than this is not an address worth a line.
#[cfg(any(target_os = "linux", target_os = "macos"))]
const XATTR_MOST: usize = 8192;

/// One extended attribute's value, through a link to what it leads to. None
/// where there is none, or the filesystem keeps none.
#[cfg(target_os = "linux")]
fn read_xattr(path: &Path, name: &str) -> Option<Vec<u8>> {
    use std::os::unix::ffi::OsStrExt;
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let c_name = std::ffi::CString::new(name).ok()?;
    let mut buffer = vec![0u8; XATTR_MOST];
    // SAFETY: both strings are NUL-terminated, and the buffer is as long as
    // the size passed.
    let read = unsafe { libc::getxattr(c_path.as_ptr(), c_name.as_ptr(), buffer.as_mut_ptr().cast(), buffer.len()) };
    trimmed(buffer, read)
}

/// macOS's getxattr takes a position, for resource forks, and options; 0 for
/// both reads from the start and follows a link.
#[cfg(target_os = "macos")]
fn read_xattr(path: &Path, name: &str) -> Option<Vec<u8>> {
    use std::os::unix::ffi::OsStrExt;
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let c_name = std::ffi::CString::new(name).ok()?;
    let mut buffer = vec![0u8; XATTR_MOST];
    // SAFETY: both strings are NUL-terminated, and the buffer is as long as
    // the size passed.
    let read = unsafe { libc::getxattr(c_path.as_ptr(), c_name.as_ptr(), buffer.as_mut_ptr().cast(), buffer.len(), 0, 0) };
    trimmed(buffer, read)
}

/// The bytes getxattr filled, without the NUL some writers end a C string
/// with.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn trimmed(mut buffer: Vec<u8>, read: isize) -> Option<Vec<u8>> {
    if read <= 0 {
        return None;
    }
    buffer.truncate(read as usize);
    while buffer.last() == Some(&0) {
        buffer.pop();
    }
    Some(buffer)
}

/// A Zone.Identifier's address: HostUrl, or ReferrerUrl for a tab's own.
/// Written as INI text, by some in UTF-16.
#[cfg(any(windows, test))]
fn zone_address(stream: &[u8]) -> Option<String> {
    let text = match stream {
        [0xff, 0xfe, rest @ ..] => String::from_utf16_lossy(&rest.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect::<Vec<_>>()),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(stream).into_owned(),
    };
    let value = |key: &str| {
        text.lines().find_map(|line| {
            let (name, value) = line.split_once('=')?;
            name.trim().eq_ignore_ascii_case(key).then(|| value.trim().to_string())
        })
    };
    address_or_page(value("HostUrl").as_deref(), value("ReferrerUrl").as_deref())
}

/// The strings in a property list - the binary kind macOS writes, or XML - in
/// order, from a list or a lone string. Only what kMDItemWhereFroms holds is
/// read; anything else is passed over.
#[cfg(any(target_os = "macos", test))]
fn plist_strings(data: &[u8]) -> Vec<String> {
    if data.starts_with(b"bplist00") {
        return binary_plist_strings(data).unwrap_or_default();
    }
    // XML: each <string> in turn, its five escapes undone - &amp; last, so
    // &amp;lt; stays &lt;.
    let text = String::from_utf8_lossy(data);
    text.split("<string>")
        .skip(1)
        .filter_map(|part| part.split_once("</string>"))
        .map(|(inside, _)| inside.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&"))
        .collect()
}

/// A binary plist: objects found through the offset table its trailer points
/// to, the top one a list of strings or a string.
#[cfg(any(target_os = "macos", test))]
fn binary_plist_strings(data: &[u8]) -> Option<Vec<String>> {
    let number = |bytes: &[u8]| bytes.iter().fold(0u64, |total, &byte| total << 8 | u64::from(byte));
    let trailer = data.get(data.len().checked_sub(32)?..)?;
    let (offset_size, reference_size) = (usize::from(trailer[6]), usize::from(trailer[7]));
    let (count, top, table) = (number(&trailer[8..16]), number(&trailer[16..24]), number(&trailer[24..32]));
    if !(1..=8).contains(&offset_size) || !(1..=8).contains(&reference_size) || top >= count {
        return None;
    }
    let offset_of = |object: u64| -> Option<usize> {
        if object >= count {
            return None;
        }
        let at = usize::try_from(table.checked_add(object.checked_mul(offset_size as u64)?)?).ok()?;
        usize::try_from(number(data.get(at..at.checked_add(offset_size)?)?)).ok()
    };
    // An object's length - in the marker's low half, or from 15 up in an
    // integer after it - and where its contents start.
    let length_at = |at: usize| -> Option<(usize, usize)> {
        let low = usize::from(data.get(at)? & 0x0f);
        if low < 0x0f {
            return Some((low, at + 1));
        }
        let marker = *data.get(at + 1)?;
        if marker >> 4 != 0x1 || marker & 0x0f > 3 {
            return None;
        }
        let size = 1usize << (marker & 0x0f);
        let length = usize::try_from(number(data.get(at + 2..at + 2 + size)?)).ok()?;
        Some((length, at + 2 + size))
    };
    let string_at = |object: u64| -> Option<String> {
        let at = offset_of(object)?;
        let (length, start) = length_at(at)?;
        match data.get(at)? >> 4 {
            0x5 => Some(String::from_utf8_lossy(data.get(start..start.checked_add(length)?)?).into_owned()),
            0x6 => {
                let bytes = data.get(start..start.checked_add(length.checked_mul(2)?)?)?;
                Some(String::from_utf16_lossy(&bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_be_bytes(*pair)).collect::<Vec<_>>()))
            }
            _ => None,
        }
    };

    let at = offset_of(top)?;
    if data.get(at)? >> 4 != 0xa {
        return Some(string_at(top).into_iter().collect());
    }
    let (length, start) = length_at(at)?;
    Some(
        (0..length)
            .filter_map(|index| {
                let reference = start.checked_add(index.checked_mul(reference_size)?)?;
                string_at(number(data.get(reference..reference.checked_add(reference_size)?)?))
            })
            .collect(),
    )
}

/// The directory the profiles are under: the home directory, or on Windows the
/// roaming application data. None in tests, which must not copy the history
/// of whoever runs them.
fn history_home() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    let variable = if cfg!(windows) { "APPDATA" } else { "HOME" };
    std::env::var_os(variable).filter(|home| !home.is_empty()).map(PathBuf::from)
}

/// Where Firefox and the browsers built on it keep their profiles: on Linux
/// as installed, as a Flatpak and as a Snap.
#[cfg(not(any(target_os = "macos", windows)))]
const PROFILE_ROOTS: &[&str] = &[
    ".mozilla/firefox",
    ".zen",
    ".librewolf",
    ".floorp",
    ".waterfox",
    ".var/app/org.mozilla.firefox/.mozilla/firefox",
    ".var/app/app.zen_browser.zen/.zen",
    ".var/app/io.gitlab.librewolf-community/.librewolf",
    ".var/app/one.ablaze.floorp/.floorp",
    "snap/firefox/common/.mozilla/firefox",
];

/// On macOS, under the home directory.
#[cfg(target_os = "macos")]
const PROFILE_ROOTS: &[&str] = &[
    "Library/Application Support/Firefox/Profiles",
    "Library/Application Support/zen/Profiles",
    "Library/Application Support/librewolf/Profiles",
    "Library/Application Support/Floorp/Profiles",
    "Library/Application Support/Waterfox/Profiles",
];

/// On Windows, under the roaming application data.
#[cfg(windows)]
const PROFILE_ROOTS: &[&str] = &["Mozilla/Firefox/Profiles", "zen/Profiles", "librewolf/Profiles", "Floorp/Profiles", "Waterfox/Profiles"];

/// Each finished download: the file it was saved to, as a file: address, the
/// address it came from, and what Firefox noted of it when done - its size,
/// and whether it was deleted from the browser's list.
const DOWNLOADS_QUERY: &str = "SELECT a.dateAdded, a.content, h.url, m.content FROM moz_annos a \
     JOIN moz_anno_attributes n ON n.id = a.anno_attribute_id \
     JOIN moz_places h ON h.id = a.place_id \
     LEFT JOIN moz_annos m ON m.place_id = a.place_id \
     AND m.anno_attribute_id = (SELECT id FROM moz_anno_attributes WHERE name = 'downloads/metaData') \
     WHERE n.name = 'downloads/destinationFileURI'";

/// A download as the history has it.
#[derive(Clone, Debug, PartialEq)]
struct Download {
    url: String,
    /// Its size when done, where Firefox noted it.
    size: Option<u64>,
}

/// While the browser is in use its history changes by the minute, and a read
/// copies the whole of it; a file not found looks again no sooner than this.
const HISTORY_RECHECK: Duration = Duration::from_secs(5);

/// The databases' sizes and times when read: (database, itself, its log).
type Stamps = Vec<(PathBuf, Option<(SystemTime, u64)>, Option<(SystemTime, u64)>)>;

/// The downloads every profile remembers, read once and kept until a
/// history changes.
struct History {
    stamps: Stamps,
    checked: Instant,
    downloads: HashMap<PathBuf, Download>,
    /// No sqlite3 to read them with: not looked for again this run.
    no_reader: bool,
}

static HISTORY: Mutex<Option<History>> = Mutex::new(None);

/// What the browsers' histories say the file was downloaded from. Only the
/// detail thread asks, so the lock is never waited on.
fn from_history(path: &Path) -> Option<String> {
    let home = history_home()?;
    let mut kept = HISTORY.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(history) = kept.as_mut() {
        if let Some(url) = lookup(&history.downloads, path) {
            return Some(url);
        }
        if history.no_reader || history.checked.elapsed() < HISTORY_RECHECK {
            return None;
        }
        history.checked = Instant::now();
    }

    let databases = databases_under(&home);
    let stamps = stamps_of(&databases);
    if kept.as_ref().is_some_and(|history| history.stamps == stamps) {
        return None;
    }
    let (downloads, no_reader, stamps) = match read_histories(&databases, &std::env::temp_dir()) {
        Ok(downloads) => (downloads, false, stamps),
        Err(Unread::NoReader) => (HashMap::new(), true, stamps),
        // Nowhere to copy them: what was read before kept, and tried again at
        // the next look, as though the histories had changed.
        Err(Unread::NoRoom) => (kept.take().map(|history| history.downloads).unwrap_or_default(), false, Stamps::new()),
    };
    let url = lookup(&downloads, path);
    *kept = Some(History {
        stamps,
        checked: Instant::now(),
        downloads,
        no_reader,
    });
    url
}

/// The file as the panel reached it, or as the browser saved it: through a
/// link to a directory, the two differ. Only while it is the size the
/// download was: a file of another size there since - another of the name,
/// saved from somewhere else - did not come from it.
fn lookup(downloads: &HashMap<PathBuf, Download>, path: &Path) -> Option<String> {
    if downloads.is_empty() {
        return None;
    }
    let download = downloads.get(path).or_else(|| downloads.get(&fs::canonicalize(path).ok()?))?;
    match download.size {
        Some(size) if fs::metadata(path).ok()?.len() != size => None,
        _ => Some(download.url.clone()),
    }
}

/// Every profile's places.sqlite under the roots.
fn databases_under(home: &Path) -> Vec<PathBuf> {
    let mut databases: Vec<PathBuf> = PROFILE_ROOTS
        .iter()
        .filter_map(|root| fs::read_dir(home.join(root)).ok())
        .flatten()
        .flatten()
        .map(|profile| profile.path().join("places.sqlite"))
        .filter(|database| database.is_file())
        .collect();
    databases.sort();
    databases
}

fn stamps_of(databases: &[PathBuf]) -> Stamps {
    let stamp = |path: &Path| fs::metadata(path).ok().and_then(|metadata| Some((metadata.modified().ok()?, metadata.len())));
    databases.iter().map(|database| (database.clone(), stamp(database), stamp(&log_of(database)))).collect()
}

/// The write-ahead log beside a database, where its newest changes wait.
fn log_of(database: &Path) -> PathBuf {
    let mut name = database.as_os_str().to_owned();
    name.push("-wal");
    PathBuf::from(name)
}

/// Why the histories could not be read.
#[derive(Debug, PartialEq)]
enum Unread {
    /// No sqlite3 to read them with - not to be had by asking again.
    NoReader,
    /// No directory of our own to copy them into, under `temp`.
    NoRoom,
}

/// The downloads in all the databases, by the file each was saved to. A
/// running browser holds its history locked, and a read past the lock misses
/// what is still in the log - the newest downloads. So each is copied with its
/// log into a directory under `temp` only this user can enter, read there and
/// removed.
fn read_histories(databases: &[PathBuf], temp: &Path) -> Result<HashMap<PathBuf, Download>, Unread> {
    let mut rows: Vec<(i64, PathBuf, Download)> = Vec::new();
    if databases.is_empty() {
        return Ok(HashMap::new());
    }
    let scratch = temp.join(format!("fm84-history-{}", std::process::id()));
    let _ = fs::remove_dir_all(&scratch);
    private_dir(&scratch).map_err(|_| Unread::NoRoom)?;
    let copy = scratch.join("places.sqlite");
    let mut reader = true;
    for database in databases {
        let _ = fs::remove_file(log_of(&copy));
        if fs::copy(database, &copy).is_err() || (log_of(database).is_file() && fs::copy(log_of(database), log_of(&copy)).is_err()) {
            continue;
        }
        let output = Command::new("sqlite3").args(["-readonly", "-ascii"]).arg(&copy).arg(DOWNLOADS_QUERY).stdin(Stdio::null()).stderr(Stdio::null()).output();
        match output {
            Ok(output) if output.status.success() => rows.extend(parse_downloads(&output.stdout)),
            Ok(_) => {}
            Err(_) => {
                reader = false;
                break;
            }
        }
    }
    let _ = fs::remove_dir_all(&scratch);
    if !reader {
        return Err(Unread::NoReader);
    }
    rows.sort_by_key(|(added, _, _)| *added);
    Ok(rows.into_iter().map(|(_, file, download)| (file, download)).collect())
}

#[cfg(unix)]
fn private_dir(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().mode(0o700).create(path)
}

#[cfg(not(unix))]
fn private_dir(path: &Path) -> std::io::Result<()> {
    fs::create_dir(path)
}

/// sqlite3's -ascii output: rows apart by 0x1E, fields by 0x1F. A download
/// deleted from the browser's list is left out: what is at its path now is
/// something else.
fn parse_downloads(output: &[u8]) -> Vec<(i64, PathBuf, Download)> {
    output
        .split(|&byte| byte == 0x1e)
        .filter_map(|row| {
            let mut fields = row.split(|&byte| byte == 0x1f);
            let added = std::str::from_utf8(fields.next()?).ok()?.trim().parse().unwrap_or(0);
            let file = file_address_path(std::str::from_utf8(fields.next()?).ok()?)?;
            let url = usable(&String::from_utf8_lossy(fields.next()?))?;
            let noted = String::from_utf8_lossy(fields.next().unwrap_or_default());
            if json_value(&noted, "deleted") == Some("true") {
                return None;
            }
            let size = json_value(&noted, "fileSize").and_then(|size| size.parse().ok());
            Some((added, file, Download { url, size }))
        })
        .collect()
}

/// A bare value - a number, true or false - in Firefox's flat JSON note of a
/// download, as {"state":1,"deleted":false,"endTime":...,"fileSize":1273}.
fn json_value<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let after = &json[json.find(&format!("\"{key}\""))? + key.len() + 2..];
    let value = after.trim_start().strip_prefix(':')?.trim_start();
    Some(value[..value.find([',', '}']).unwrap_or(value.len())].trim())
}

/// The path in a file: address, its %XX escapes undone into the name's own
/// bytes - on Windows, file:///C:/Users/... as C:\Users\....
fn file_address_path(address: &str) -> Option<PathBuf> {
    let escaped = address.strip_prefix("file://")?.as_bytes();
    if escaped.first() != Some(&b'/') {
        return None;
    }
    let mut bytes = Vec::with_capacity(escaped.len());
    let mut at = 0;
    while at < escaped.len() {
        // Exactly two hex digits: from_str_radix would also take a sign.
        let byte = escaped
            .get(at + 1..at + 3)
            .filter(|pair| escaped[at] == b'%' && pair.iter().all(u8::is_ascii_hexdigit))
            .and_then(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok());
        match byte {
            Some(byte) => {
                bytes.push(byte);
                at += 3;
            }
            None => {
                bytes.push(escaped[at]);
                at += 1;
            }
        }
    }
    Some(path_from_bytes(bytes))
}

#[cfg(unix)]
fn path_from_bytes(bytes: Vec<u8>) -> PathBuf {
    use std::os::unix::ffi::OsStringExt;
    PathBuf::from(std::ffi::OsString::from_vec(bytes))
}

#[cfg(not(unix))]
fn path_from_bytes(bytes: Vec<u8>) -> PathBuf {
    PathBuf::from(drive_path(&String::from_utf8_lossy(&bytes)))
}

/// /C:/Users/colt, as a file: address has it, as Windows writes it:
/// C:\Users\colt.
#[cfg(any(not(unix), test))]
fn drive_path(text: &str) -> String {
    let bytes = text.as_bytes();
    let drive = bytes.len() >= 3 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':';
    text[usize::from(drive)..].replace('/', "\\")
}

#[cfg(test)]
mod tests;
