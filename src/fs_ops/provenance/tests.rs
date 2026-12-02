use super::*;

/// A scratch directory of the test's own, empty.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fm84-provenance-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Set an extended attribute as a browser would; false where the filesystem
/// keeps none, and the test has nothing to look at.
#[cfg(target_os = "linux")]
fn set_xattr(path: &Path, name: &str, value: &[u8]) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
    let c_name = std::ffi::CString::new(name).unwrap();
    // SAFETY: both strings are NUL-terminated, and the value is as long as the
    // size passed.
    unsafe { libc::setxattr(c_path.as_ptr(), c_name.as_ptr(), value.as_ptr().cast(), value.len(), 0) == 0 }
}

/// The address the file was taken from; the page instead when the address
/// lived only in a tab; nothing for a file no browser wrote.
#[cfg(target_os = "linux")]
#[test]
fn a_download_says_where_it_came_from() {
    let dir = scratch("xattr");
    let (fetched, blob, plain) = (dir.join("fetched.pdf"), dir.join("blob.png"), dir.join("plain.txt"));
    for file in [&fetched, &blob, &plain] {
        fs::write(file, "x").unwrap();
    }
    if !set_xattr(&fetched, "user.xdg.origin.url", b"https://example.com/paper.pdf\0") {
        fs::remove_dir_all(&dir).unwrap();
        return;
    }
    set_xattr(&fetched, "user.xdg.referrer.url", b"https://example.com/");
    set_xattr(&blob, "user.xdg.origin.url", b"blob:https://example.com/1234");
    set_xattr(&blob, "user.xdg.referrer.url", b"https://example.com/gallery");

    assert_eq!(download_origin(&fetched).as_deref(), Some("https://example.com/paper.pdf"));
    assert_eq!(download_origin(&blob).as_deref(), Some("https://example.com/gallery"));
    assert_eq!(download_origin(&plain), None);
    let described = crate::fs_ops::describe(&fetched, false, true).unwrap();
    assert_eq!(described.origin.as_deref(), Some("https://example.com/paper.pdf"));
    assert_eq!(crate::fs_ops::describe(&fetched, false, false).unwrap().origin, None, "not asked for");
    assert_eq!(crate::fs_ops::describe(&dir, true, true).unwrap().origin, None);

    fs::remove_dir_all(&dir).unwrap();
}

/// A file: address back to the path, its escapes undone; anything else
/// refused.
#[cfg(unix)]
#[test]
fn a_file_address_becomes_its_path() {
    assert_eq!(file_address_path("file:///home/colt/Downloads/Da%20li%20je.htm"), Some(PathBuf::from("/home/colt/Downloads/Da li je.htm")));
    assert_eq!(file_address_path("file:///tmp/%C4%8Daj.txt"), Some(PathBuf::from("/tmp/čaj.txt")));
    // Not an escape: kept as written.
    assert_eq!(file_address_path("file:///tmp/100%.txt"), Some(PathBuf::from("/tmp/100%.txt")));
    assert_eq!(file_address_path("file:///tmp/%+1"), Some(PathBuf::from("/tmp/%+1")));
    assert_eq!(file_address_path("https://example.com/a"), None);
    assert_eq!(file_address_path("file://host/share/a"), None);
}

/// sqlite3's rows read apart; a tab's own blob: address, or a row not a file,
/// left out.
#[test]
fn sqlite_rows_become_downloads() {
    let output = b"2\x1ffile:///tmp/a.pdf\x1fhttps://example.com/a.pdf\x1f{\"state\":1,\"deleted\":false,\"endTime\":9,\"fileSize\":1273}\x1e\
        1\x1ffile:///tmp/b.png\x1fblob:https://example.com/9\x1f\x1e\
        3\x1fnot a file\x1fhttps://example.com/\x1f\x1e\
        4\x1ffile:///tmp/gone.zip\x1fhttps://example.com/gone.zip\x1f{\"deleted\": true, \"fileSize\": 5}\x1e\
        5\x1ffile:///tmp/old.zip\x1fhttps://example.com/old.zip\x1f\x1e";
    let download = |url: &str, size| Download { url: url.to_string(), size };
    assert_eq!(
        parse_downloads(output),
        [
            (2, PathBuf::from("/tmp/a.pdf"), download("https://example.com/a.pdf", Some(1273))),
            (5, PathBuf::from("/tmp/old.zip"), download("https://example.com/old.zip", None)),
        ]
    );
}

/// Every profile with a history, in each place a browser keeps them.
#[cfg(not(any(target_os = "macos", windows)))]
#[test]
fn profiles_are_found_under_home() {
    let home = scratch("home");
    for profile in [".zen/abc.Default (beta)", ".mozilla/firefox/xyz.default-release", "snap/firefox/common/.mozilla/firefox/s.default"] {
        fs::create_dir_all(home.join(profile)).unwrap();
        fs::write(home.join(profile).join("places.sqlite"), "").unwrap();
    }
    fs::create_dir_all(home.join(".zen/empty.Profile")).unwrap();

    let found: Vec<PathBuf> = databases_under(&home).into_iter().map(|database| database.strip_prefix(&home).unwrap().to_path_buf()).collect();
    assert_eq!(
        found,
        [
            PathBuf::from(".mozilla/firefox/xyz.default-release/places.sqlite"),
            PathBuf::from(".zen/abc.Default (beta)/places.sqlite"),
            PathBuf::from("snap/firefox/common/.mozilla/firefox/s.default/places.sqlite"),
        ]
    );
    fs::remove_dir_all(&home).unwrap();
}

/// A history read through sqlite3: each file by its last download, and the
/// copy it was read from gone after.
#[cfg(unix)]
#[test]
fn a_history_says_where_files_came_from() {
    if Command::new("sqlite3").arg("-version").output().is_err() {
        return;
    }
    let dir = scratch("places");
    let database = dir.join("places.sqlite");
    let at = |name: &str| format!("file://{}/{name}", dir.display());
    let made = Command::new("sqlite3")
        .arg(&database)
        .arg(format!(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE moz_places (id INTEGER PRIMARY KEY, url TEXT);
             CREATE TABLE moz_anno_attributes (id INTEGER PRIMARY KEY, name TEXT);
             CREATE TABLE moz_annos (id INTEGER PRIMARY KEY, place_id INTEGER, anno_attribute_id INTEGER, content TEXT, dateAdded INTEGER);
             INSERT INTO moz_anno_attributes VALUES (1, 'downloads/destinationFileURI'), (2, 'downloads/metaData');
             INSERT INTO moz_places VALUES (1, 'https://old.example/a.pdf'), (2, 'https://new.example/a.pdf'), (3, 'https://example.com/b%20c.zip'), (4, 'https://example.com/swapped.txt');
             INSERT INTO moz_annos VALUES (1, 2, 1, '{a}', 20), (2, 1, 1, '{a}', 10), (3, 3, 1, '{b}', 30), (4, 3, 2, '{{\"state\":1,\"deleted\":false,\"fileSize\":3}}', 30),
                 (5, 4, 1, '{swapped}', 40), (6, 4, 2, '{{\"state\":1,\"deleted\":false,\"fileSize\":100}}', 40);",
            a = at("a.pdf"),
            b = at("b%20c.zip"),
            swapped = at("swapped.txt"),
        ))
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(made.success());
    fs::write(dir.join("a.pdf"), "any size").unwrap();
    fs::write(dir.join("b c.zip"), "abc").unwrap();
    // Another file of the name since, not the 100 bytes downloaded.
    fs::write(dir.join("swapped.txt"), "other").unwrap();

    let downloads = read_histories(std::slice::from_ref(&database), &std::env::temp_dir()).unwrap();
    assert_eq!(downloads.len(), 3);
    assert_eq!(lookup(&downloads, &dir.join("a.pdf")).as_deref(), Some("https://new.example/a.pdf"));
    assert_eq!(lookup(&downloads, &dir.join("b c.zip")).as_deref(), Some("https://example.com/b%20c.zip"));
    assert_eq!(lookup(&downloads, &dir.join("swapped.txt")), None);
    assert!(!std::env::temp_dir().join(format!("fm84-history-{}", std::process::id())).exists());

    assert_eq!(read_histories(&[], &std::env::temp_dir()), Ok(HashMap::new()));

    // Nowhere to copy to is not the same as no sqlite3: it is asked again.
    let not_a_dir = dir.join("not a directory");
    fs::write(&not_a_dir, "").unwrap();
    assert_eq!(read_histories(std::slice::from_ref(&database), &not_a_dir), Err(Unread::NoRoom));
    fs::remove_dir_all(&dir).unwrap();
}

/// Windows' Zone.Identifier: HostUrl, or ReferrerUrl for a tab's own; in
/// UTF-8 or UTF-16, as different writers leave it.
#[test]
fn a_zone_identifier_gives_its_address() {
    let zone = "[ZoneTransfer]\r\nZoneId=3\r\nReferrerUrl=https://example.com/\r\nHostUrl=https://example.com/setup.exe\r\n";
    assert_eq!(zone_address(zone.as_bytes()).as_deref(), Some("https://example.com/setup.exe"));
    let utf16: Vec<u8> = [0xff, 0xfe].into_iter().chain(zone.encode_utf16().flat_map(u16::to_le_bytes)).collect();
    assert_eq!(zone_address(&utf16).as_deref(), Some("https://example.com/setup.exe"));
    let blob = "[ZoneTransfer]\nZoneId=3\nReferrerUrl=https://example.com/gallery\nHostUrl=blob:https://example.com/42\n";
    assert_eq!(zone_address(blob.as_bytes()).as_deref(), Some("https://example.com/gallery"));
    assert_eq!(zone_address(b"[ZoneTransfer]\nZoneId=3\n"), None);
}

/// A binary plist as macOS writes kMDItemWhereFroms: a list, here of a long
/// ASCII string and a UTF-16 one.
fn where_froms(address: &str, page: &str) -> Vec<u8> {
    let mut data = b"bplist00".to_vec();
    let mut offsets = vec![data.len() as u8];
    data.extend([0xa2, 1, 2]);
    offsets.push(data.len() as u8);
    data.extend([0x5f, 0x10, address.len() as u8]);
    data.extend(address.bytes());
    offsets.push(data.len() as u8);
    let units: Vec<u16> = page.encode_utf16().collect();
    data.extend([0x6f, 0x10, units.len() as u8]);
    data.extend(units.iter().flat_map(|unit| unit.to_be_bytes()));
    let table = data.len() as u64;
    data.extend(&offsets);
    data.extend([0, 0, 0, 0, 0, 0, 1, 1]);
    data.extend(3u64.to_be_bytes());
    data.extend(0u64.to_be_bytes());
    data.extend(table.to_be_bytes());
    data
}

/// macOS' Where from: the strings in order, from the binary form or XML; a
/// broken one reads as nothing, not a panic.
#[test]
fn a_where_from_plist_gives_its_strings() {
    let binary = where_froms("https://example.com/disk.dmg", "https://exämple.com/");
    assert_eq!(plist_strings(&binary), ["https://example.com/disk.dmg", "https://exämple.com/"]);
    for cut in 0..binary.len() {
        let _ = plist_strings(&binary[..cut]);
    }
    let mut wrong = binary.clone();
    let at = wrong.len() - 9;
    wrong[at] = 0xff;
    assert!(plist_strings(&wrong).is_empty());

    let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><array><string>https://example.com/a?b=1&amp;c=2</string><string>https://example.com/</string></array></plist>"#;
    assert_eq!(plist_strings(xml), ["https://example.com/a?b=1&c=2", "https://example.com/"]);
    assert_eq!(address_or_page(Some("blob:https://x/1"), Some("https://x/")).as_deref(), Some("https://x/"));
}

/// A file: address of a Windows path, as Firefox records it there.
#[test]
fn a_drive_address_becomes_a_windows_path() {
    assert_eq!(drive_path("/C:/Users/colt/Downloads/a b.zip"), r"C:\Users\colt\Downloads\a b.zip");
    assert_eq!(drive_path("/server/share/a"), r"\server\share\a");
}
