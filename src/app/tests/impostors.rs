//! Alt+Shift+I: files whose bytes are not what their names say, judged by a
//! signature, by reading as text, and by entropy.

use super::*;
use crate::app::{Found, Verdict, judge};
use std::time::{Duration, Instant};

/// Bytes that look random, as encrypted ones do: xorshift, the same each run.
fn noise(length: usize) -> Vec<u8> {
    let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
    (0..length)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 24) as u8
        })
        .collect()
}

/// A PDF's start, then pages of bytes in a narrow range, as a real one has.
fn pdf() -> Vec<u8> {
    let mut bytes = b"%PDF-1.7\n".to_vec();
    bytes.extend((0..4096).map(|index| b"0123456789 obj<<>>\n"[index % 19]));
    bytes
}

#[test]
fn a_file_that_is_what_its_name_says_passes() {
    assert_eq!(judge("report.pdf", &pdf()), None);
    assert_eq!(judge("REPORT.PDF", &pdf()), None, "names in any case");
    assert_eq!(judge("notes.txt", "Grüße, plain text\n".repeat(100).as_bytes()), None);
    assert_eq!(judge("photo.png", b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"), None);
    // Office files are zips.
    assert_eq!(judge("budget.xlsx", b"PK\x03\x04\x14\0\x06\0"), None);
    // Compressed, as it says: random-looking and fine.
    let mut gzip = b"\x1f\x8b\x08\0".to_vec();
    gzip.extend(noise(8192));
    assert_eq!(judge("logs.tar.gz", &gzip), None);
    // Encrypted on purpose, and nothing known: no judgement.
    assert_eq!(judge("secrets.gpg", &noise(8192)), None);
    assert_eq!(judge("blob.bin", &noise(8192)), None);
    assert_eq!(judge("Makefile", &noise(8192)), None);
    assert_eq!(judge(".bashrc", &noise(8192)), None, "a hidden file has no extension");
    assert_eq!(judge("empty.png", b""), None);
}

#[test]
fn another_format_inside_is_named() {
    assert_eq!(
        judge("holiday.jpg", &pdf()),
        Some(Verdict::Disguised {
            found: Found::Format("PDF"),
            named: "jpg".into()
        })
    );
    assert_eq!(
        judge("data.csv", b"PK\x03\x04\x14\0\x06\0\0\0"),
        Some(Verdict::Disguised {
            found: Found::Format("ZIP"),
            named: "csv".into()
        })
    );
    // A program in a document's clothes, told by its PE header.
    let mut exe = vec![0u8; 0x100];
    exe[..2].copy_from_slice(b"MZ");
    exe[0x3c] = 0x80;
    exe[0x80..0x84].copy_from_slice(b"PE\0\0");
    assert_eq!(
        judge("invoice.pdf", &exe),
        Some(Verdict::Disguised {
            found: Found::Format("EXE"),
            named: "pdf".into()
        })
    );
    // Two letters alone accuse nothing: text that starts with MZ is text.
    assert_eq!(judge("names.txt", b"MZ Mazda, a car\n"), None);
}

#[test]
fn text_where_a_format_is_promised_is_named() {
    let page = b"\n  <!DOCTYPE html><html><body>404 Not Found</body></html>";
    assert_eq!(judge("release.zip", page), Some(Verdict::Disguised { found: Found::Html, named: "zip".into() }));
    assert_eq!(judge("scan.png", b"just some words"), Some(Verdict::Disguised { found: Found::Text, named: "png".into() }));
}

#[test]
fn random_bytes_where_a_format_or_text_is_promised_look_encrypted() {
    let scrambled = noise(8192);
    assert_eq!(judge("photo.jpg", &scrambled), Some(Verdict::Scrambled { named: "jpg".into() }));
    assert_eq!(judge("diary.txt", &scrambled), Some(Verdict::Scrambled { named: "txt".into() }));
    // What ransomware leaves: its own name after the old one.
    assert_eq!(judge("photo.jpg.locked", &scrambled), Some(Verdict::Scrambled { named: "jpg.locked".into() }));
    // Too little to tell random from not.
    assert_eq!(judge("diary.txt", &noise(200)), None);
}

#[test]
fn a_strict_format_without_its_signature_is_unsigned() {
    let flat = vec![7u8; 4096];
    assert_eq!(judge("song.flac", &flat), Some(Verdict::Unsigned { format: "FLAC" }));
    // MP3s may start otherwise; only another format accuses one.
    assert_eq!(judge("song.mp3", &flat), None);
    assert_eq!(
        judge("song.mp3", &pdf()),
        Some(Verdict::Disguised {
            found: Found::Format("PDF"),
            named: "mp3".into()
        })
    );
}

#[test]
fn verdicts_read_as_sentences() {
    assert_eq!(
        Verdict::Disguised {
            found: Found::Format("PDF"),
            named: "jpg".into()
        }
        .describe(),
        "PDF inside, named .jpg"
    );
    assert_eq!(Verdict::Scrambled { named: "jpg.locked".into() }.describe(), "Looks encrypted, named .jpg.locked");
    assert_eq!(Verdict::Unsigned { format: "PNG" }.describe(), "No PNG signature in it");
}

fn hunt(app_state: &mut AppState) {
    app_state.hunt_impostors();
    let started = Instant::now();
    while app_state.workers.job.is_some() {
        assert!(started.elapsed() < Duration::from_secs(10), "the hunt never finished");
        std::thread::sleep(Duration::from_millis(5));
        app_state.poll_transfer();
    }
}

#[test]
fn impostors_are_fed_to_the_panel_the_most_alarming_first() {
    let dir = std::env::temp_dir().join(format!("fm84-impostors-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("docs")).unwrap();
    std::fs::write(dir.join("docs/a-invoice.jpg"), pdf()).unwrap();
    std::fs::write(dir.join("docs/b-diary.txt"), noise(8192)).unwrap();
    std::fs::write(dir.join("docs/real.pdf"), pdf()).unwrap();
    std::fs::write(dir.join("notes.txt"), "fine").unwrap();

    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.open_dir(Side::Left, dir.clone(), None);
    app_state.active_side = Side::Left;
    hunt(&mut app_state);
    assert_eq!(app_state.error, None);

    let flat = app_state.left.flat.as_ref().expect("fed to the panel");
    assert_eq!(flat.kind, crate::app::FeedKind::Impostors);
    let feed: Vec<std::path::PathBuf> = flat.feed.as_ref().unwrap().iter().map(|(path, _)| path.clone()).collect();
    // What looks encrypted before what is disguised.
    assert_eq!(feed, [std::path::Path::new("docs/b-diary.txt"), std::path::Path::new("docs/a-invoice.jpg")]);
    assert!(app_state.left.selected.is_empty());
    assert_eq!(app_state.impostor_verdict(&dir.join("docs/a-invoice.jpg")).map(Verdict::describe).as_deref(), Some("PDF inside, named .jpg"));

    // Gone from the hunt's list, the verdicts are no longer shown.
    app_state.left.flat = None;
    assert_eq!(app_state.impostor_verdict(&dir.join("docs/a-invoice.jpg")), None);

    // None found: said so, and the panel is left alone.
    std::fs::remove_dir_all(dir.join("docs")).unwrap();
    app_state.reload_panel(Side::Left, None);
    hunt(&mut app_state);
    assert_eq!(app_state.find_note.as_deref(), Some("No impostors here"));
    assert!(app_state.left.flat.is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}
