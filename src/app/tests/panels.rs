//! Loading directories into the panels, tabs and their history, and what
//! arrives from the background threads.

use super::*;

/// A file name is bytes, not necessarily UTF-8. Displayed strings come from
/// to_string_lossy, so joining one back names a file that does not exist -
/// every path must come from the filesystem's own name.
#[cfg(unix)]
#[test]
fn a_name_that_is_not_utf8_still_names_its_file() {
    use std::os::unix::ffi::OsStrExt;

    let dir = std::env::temp_dir().join(format!("fm84-latin1-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // "café.txt" in Latin-1, which is not valid UTF-8.
    let raw = std::ffi::OsStr::from_bytes(b"caf\xe9.txt");
    std::fs::write(dir.join(raw), "contents").unwrap();

    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.open_dir(Side::Left, dir.clone(), None);
    let item = app_state.left.children.iter().find(|item| item.name_full != "..").unwrap().clone();
    // Blank while the stem was also read lossily, leaving the column empty.
    assert!(!item.name.is_empty());

    let index = app_state.left.children.iter().position(|row| row.name_full == item.name_full).unwrap();
    app_state.left.state.select(Some(index));
    let (path, _, _) = app_state.cursor_target().unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "contents");
    // What the shown name alone would give, and what every operation used to
    // get: a path with a replacement character, naming nothing on disk.
    assert!(!dir.join(&item.name_full).exists());

    std::fs::remove_dir_all(&dir).unwrap();
}

/// A file named `...` has `..` as its stem. Mistaken for the parent row by
/// that, it was entered as the way up, and could not be selected, renamed,
/// copied or deleted.
#[test]
fn a_file_called_three_dots_is_not_the_parent_entry() {
    let dir = std::env::temp_dir().join(format!("fm84-three-dots-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("..."), "dots").unwrap();

    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.open_dir(Side::Left, dir.clone(), Some("...".as_ref()));
    let item = &app_state.left.children[app_state.left.state.selected().unwrap()];
    assert_eq!(item.name, "..");
    assert!(!item.is_parent());
    assert!(app_state.left.children[0].is_parent());

    let (path, _, _) = app_state.cursor_target().unwrap();
    assert_eq!(path, dir.join("..."));
    app_state.toggle_selection_no_size();
    assert!(app_state.left.selected.contains(std::ffi::OsStr::new("...")));

    std::fs::remove_dir_all(&dir).unwrap();
}

/// The preview and detail lines cache what they gathered until the cursor
/// moves, so a file changing under a still cursor must be picked up by the
/// reread instead.
#[test]
fn a_reread_gathers_the_preview_and_the_detail_again() {
    let dir = std::env::temp_dir().join(format!("fm84-reread-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("notes.txt"), "hello").unwrap();

    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.show_preview = true;
    app_state.open_dir(Side::Left, dir.clone(), Some("notes.txt".as_ref()));
    app_state.refresh_cursor_detail();
    app_state.refresh_preview();
    assert_eq!(app_state.cursor_detail.as_ref().unwrap().size, "5 bytes");
    assert_eq!(app_state.preview.as_ref().unwrap().lines, ["hello"]);

    // The file grows in place and the panel rereads - as when saving in the
    // editor, or a copy landing on it.
    std::fs::write(dir.join("notes.txt"), "hello, a longer file now").unwrap();
    app_state.reload_panel(Side::Left, None);
    app_state.refresh_cursor_detail();
    app_state.refresh_preview();
    assert_eq!(app_state.cursor_detail.as_ref().unwrap().size, "24 bytes");
    assert_eq!(app_state.preview.as_ref().unwrap().lines, ["hello, a longer file now"]);

    std::fs::remove_dir_all(&dir).unwrap();
}

/// An unreadable directory is refused, and the panel stays instead of moving
/// there with nothing to show. The error is shown once: the refresh does not
/// raise it again after it is dismissed.
#[cfg(unix)]
#[test]
fn an_unreadable_directory_is_refused_once() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("fm84-unreadable-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let locked = dir.join("locked");
    std::fs::create_dir_all(&locked).unwrap();
    std::fs::write(dir.join("here.txt"), "").unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    // Root reads anything, so nothing is refused.
    if std::fs::read_dir(&locked).is_ok() {
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        return std::fs::remove_dir_all(&dir).unwrap();
    }

    let mut app_state = AppState::new();
    app_state.options = Options::default();
    // Watchers polling every few milliseconds, so the refresh's ticks happen
    // within the test.
    app_state.workers.watch_interval = std::time::Duration::from_millis(5);
    app_state.open_dir(Side::Left, dir.clone(), None);
    let listed = app_state.left.children.len();

    app_state.open_dir(Side::Left, locked.clone(), None);
    assert!(app_state.error.is_some());
    assert_eq!(app_state.left.dir, dir);
    assert_eq!(app_state.left.children.len(), listed);

    // Dismissed, and a refresh comes: it stays dismissed.
    app_state.reset_error();
    std::thread::sleep(std::time::Duration::from_millis(50));
    app_state.poll_watchers();
    app_state.refresh_stale_panels();
    assert!(app_state.error.is_none());

    // Made unreadable while the panel is in it: reported once, not every tick.
    app_state.open_dir(Side::Left, locked.parent().unwrap().to_path_buf(), None);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    app_state.open_dir(Side::Left, locked.clone(), None);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    app_state.reload_panel(Side::Left, None);
    assert!(app_state.error.is_some());
    app_state.reset_error();
    std::thread::sleep(std::time::Duration::from_millis(50));
    app_state.poll_watchers();
    app_state.refresh_stale_panels();
    assert!(app_state.error.is_none());

    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Each tab has its own history: a new one starts empty, and one switched away
/// from and back keeps its own.
#[test]
fn each_tab_keeps_its_own_way_back() {
    let dir = std::env::temp_dir().join(format!("fm84-tab-history-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("a")).unwrap();
    std::fs::create_dir_all(dir.join("b")).unwrap();
    let mut app_state = AppState::new();
    app_state.active_side = Side::Left;
    app_state.open_dir(Side::Left, dir.join("a"), None);
    app_state.open_dir(Side::Left, dir.join("b"), None);

    app_state.new_tab();
    app_state.travel(true);
    assert_eq!(app_state.left.dir, dir.join("b"), "a new tab has nowhere to go back to");
    app_state.open_dir(Side::Left, dir.clone(), None);

    app_state.select_tab(Side::Left, 0);
    app_state.travel(true);
    assert_eq!(app_state.left.dir, dir.join("a"));
    app_state.select_tab(Side::Left, 1);
    app_state.travel(true);
    assert_eq!(app_state.left.dir, dir.join("b"));
    // Switching tabs is not a history step for either.
    app_state.travel(true);
    assert_eq!(app_state.left.dir, dir.join("b"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn ctrl_arrows_send_the_entry_under_the_cursor_to_a_panel() {
    let dir = std::env::temp_dir().join(format!("fm84-open-in-panel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("inner")).unwrap();
    std::fs::write(dir.join("note.txt"), "").unwrap();

    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.open_dir(Side::Left, dir.clone(), None);
    app_state.open_dir(Side::Right, std::env::temp_dir(), None);
    app_state.active_side = Side::Left;
    let at = |app_state: &AppState, name: &str| app_state.left.children.iter().position(|item| item.name_full == name);
    let cursor_right = |app_state: &AppState| app_state.right.state.selected().and_then(|index| app_state.right.children.get(index)).map(|item| item.name_full.clone());

    // A directory: the other panel enters it, and focus stays.
    app_state.left.state.select(at(&app_state, "inner"));
    app_state.open_in_panel(Side::Right);
    assert_eq!(app_state.right.dir, dir.join("inner"));
    assert_eq!(app_state.active_side, Side::Left);
    assert_eq!(app_state.left.dir, dir);

    // A file: its directory, cursor on the file.
    app_state.left.state.select(at(&app_state, "note.txt"));
    app_state.open_in_panel(Side::Right);
    assert_eq!(app_state.right.dir, dir);
    assert_eq!(cursor_right(&app_state).as_deref(), Some("note.txt"));

    // The parent entry: the parent, cursor on the directory left.
    app_state.left.state.select(at(&app_state, ".."));
    app_state.open_in_panel(Side::Right);
    assert_eq!(app_state.right.dir, std::env::temp_dir());
    assert_eq!(cursor_right(&app_state), dir.file_name().map(|name| name.to_string_lossy().into_owned()));

    // Aimed at the active panel, it goes there.
    app_state.left.state.select(at(&app_state, "inner"));
    app_state.open_in_panel(Side::Left);
    assert_eq!(app_state.left.dir, dir.join("inner"));

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn tabs_keep_where_each_was_left() {
    let dir = std::env::temp_dir().join(format!("fm84-tabs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("inner")).unwrap();
    for name in ["one.txt", "two.txt"] {
        std::fs::write(dir.join(name), "").unwrap();
        std::fs::write(dir.join("inner").join(name), "").unwrap();
    }

    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.active_side = Side::Left;
    app_state.open_dir(Side::Left, dir.clone(), None);
    let at = |app_state: &AppState, name: &str| app_state.left.children.iter().position(|item| item.name_full == name);
    let cursor = |app_state: &AppState| app_state.left.state.selected().and_then(|index| app_state.left.children.get(index)).map(|item| item.name_full.clone());

    // A selection, and the cursor on two.txt in the first tab.
    app_state.left.selected.insert("one.txt".into());
    app_state.left.state.select(at(&app_state, "two.txt"));

    // A new tab: same place, nothing selected; the first keeps its own.
    app_state.new_tab();
    assert_eq!((app_state.left.tabs.list.len(), app_state.left.tabs.active), (2, 1));
    assert_eq!(app_state.left.dir, dir);
    assert!(app_state.left.selected.is_empty());
    assert_eq!(cursor(&app_state).as_deref(), Some("two.txt"));

    // Somewhere else in the second tab.
    app_state.open_dir(Side::Left, dir.join("inner"), None);
    app_state.left.selected.insert("two.txt".into());
    assert_eq!(app_state.tab_dirs(Side::Left), (vec![dir.clone(), dir.join("inner")], 1));

    // Back to the first: its directory, cursor and selection.
    app_state.select_tab(Side::Left, 0);
    assert_eq!(app_state.left.dir, dir);
    assert_eq!(cursor(&app_state).as_deref(), Some("two.txt"));
    assert_eq!(app_state.left.selected.iter().collect::<Vec<_>>(), [&std::ffi::OsString::from("one.txt")]);

    // On to the second, whose own state returns.
    app_state.cycle_tab(true);
    assert_eq!(app_state.left.dir, dir.join("inner"));
    assert_eq!(app_state.left.selected.iter().collect::<Vec<_>>(), [&std::ffi::OsString::from("two.txt")]);
    app_state.cycle_tab(true);
    assert_eq!(app_state.left.tabs.active, 0);

    // Closing a hidden tab leaves the panel alone and keeps the right one
    // active.
    app_state.select_tab(Side::Left, 1);
    app_state.close_tab(Side::Left, 0);
    assert_eq!((app_state.left.tabs.list.len(), app_state.left.tabs.active), (1, 0));
    assert_eq!(app_state.left.dir, dir.join("inner"));

    // The last tab stays.
    app_state.close_tab(Side::Left, 0);
    assert_eq!(app_state.left.tabs.list.len(), 1);

    // Closing the shown one moves to its neighbour.
    app_state.new_tab();
    app_state.open_dir(Side::Left, dir.clone(), None);
    app_state.close_tab(Side::Left, 1);
    assert_eq!(app_state.left.dir, dir.join("inner"));
    // The other panel's tabs are separate.
    assert_eq!(app_state.right.tabs.list.len(), 1);

    std::fs::remove_dir_all(&dir).unwrap();
}

/// A tab whose directory became unreadable is refused: the panel, tabs and
/// selection stay as they were, instead of the panel staying put under the
/// other tab's name and taking that tab over.
#[cfg(unix)]
#[test]
fn a_tab_that_cannot_be_read_is_refused_and_kept() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("fm84-tab-locked-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let locked = dir.join("locked");
    std::fs::create_dir_all(&locked).unwrap();
    std::fs::write(dir.join("here.txt"), "").unwrap();

    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.active_side = Side::Left;
    app_state.open_dir(Side::Left, dir.clone(), None);
    app_state.new_tab();
    app_state.open_dir(Side::Left, locked.clone(), None);
    app_state.select_tab(Side::Left, 0);
    app_state.left.selected.insert("here.txt".into());

    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    // Root reads anything, so nothing is refused.
    if std::fs::read_dir(&locked).is_ok() {
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        return std::fs::remove_dir_all(&dir).unwrap();
    }

    app_state.select_tab(Side::Left, 1);
    assert!(app_state.error.is_some());
    assert_eq!(app_state.left.tabs.active, 0);
    assert_eq!(app_state.left.dir, dir);
    assert_eq!(app_state.left.selected.len(), 1);
    assert_eq!(app_state.tab_dirs(Side::Left), (vec![dir.clone(), locked.clone()], 0));

    // Closing the shown tab would move to the locked one, so it stays too.
    app_state.reset_error();
    app_state.close_tab(Side::Left, 0);
    assert!(app_state.error.is_some());
    assert_eq!(app_state.tab_dirs(Side::Left), (vec![dir.clone(), locked.clone()], 0));
    assert_eq!(app_state.left.selected.len(), 1);

    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A directory that has not answered yet leaves the panel in place and busy,
/// with nothing acting on the rows about to be replaced; it is taken in when it
/// arrives. Built by hand, so the test controls the timing.
#[test]
fn a_slow_directory_leaves_the_panel_as_it_was_until_it_lands() {
    let dir = std::env::temp_dir().join(format!("fm84-slow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("far")).unwrap();
    std::fs::write(dir.join("far").join("there.txt"), "").unwrap();

    let mut app_state = AppState::new();
    app_state.active_side = Side::Left;
    app_state.open_dir(Side::Left, dir.clone(), None);
    let listed = app_state.left.children.len();

    let (sender, answer) = std::sync::mpsc::channel();
    app_state.left.listing = Some(crate::app::PendingListing {
        dir: dir.join("far"),
        navigate: true,
        select: None,
        tab: None,
        travel: crate::app::Travel::Go,
        answer,
        _stop: Default::default(),
        restore_flat: None,
        then_select: None,
    });
    assert!(app_state.panel_busy(Side::Left));
    // The panel is unchanged, and its tabs are locked.
    app_state.new_tab();
    assert_eq!(app_state.left.tabs.list.len(), 1);
    assert_eq!((app_state.left.dir.clone(), app_state.left.children.len()), (dir.clone(), listed));
    // Nor does a reread of the old place interfere with the new one.
    app_state.reload_panel(Side::Left, None);
    assert!(app_state.left.listing.as_ref().is_some_and(|pending| pending.dir == dir.join("far")));
    app_state.poll_listings();
    assert!(app_state.panel_busy(Side::Left), "nothing has landed yet");

    sender.send(crate::app::read_listing(&dir.join("far"), &app_state.options, None)).unwrap();
    app_state.poll_listings();
    assert!(!app_state.panel_busy(Side::Left));
    assert_eq!(app_state.left.dir, dir.join("far"));
    assert!(app_state.left.children.iter().any(|item| item.name_full == "there.txt"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A switched-to tab whose directory proves unreadable late is switched back -
/// as when Esc stops waiting for it.
#[test]
fn a_late_refusal_or_esc_puts_the_tab_back() {
    let dir = std::env::temp_dir().join(format!("fm84-late-tab-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let mut app_state = AppState::new();
    app_state.open_dir(Side::Left, dir.clone(), None);
    app_state.left.tabs = crate::app::Tabs::new(vec![dir.clone(), dir.join("locked")], 0);

    for refused in [true, false] {
        let (sender, answer) = std::sync::mpsc::channel();
        app_state.left.tabs.active = 1;
        let tab = crate::app::TabSwitch {
            selected: HashSet::new(),
            undo: crate::app::TabUndo::Active(0),
        };
        app_state.left.listing = Some(crate::app::PendingListing {
            dir: dir.join("locked"),
            navigate: true,
            select: None,
            tab: Some(tab),
            travel: crate::app::Travel::Stay,
            answer,
            _stop: Default::default(),
            restore_flat: None,
            then_select: None,
        });
        if refused {
            let denied = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
            sender
                .send(crate::app::Listed {
                    dir: Some(dir.join("locked")),
                    items: Err(denied),
                    branch: None,
                    stamp: None,
                    disk: None,
                    archive: None,
                    truncated: false,
                })
                .unwrap();
            app_state.poll_listings();
            assert!(app_state.error.is_some());
            app_state.reset_error();
        } else {
            app_state.cancel_listing(Side::Left);
        }
        assert!(!app_state.panel_busy(Side::Left));
        assert_eq!(app_state.left.tabs.active, 0);
        assert_eq!(app_state.left.dir, dir);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The watcher sees a directory change and the panel rereads; the detail lines
/// and preview arrive from their threads, the name first.
#[test]
fn changes_and_details_arrive_from_their_threads() {
    let dir = std::env::temp_dir().join(format!("fm84-watched-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("notes.txt"), "hello").unwrap();

    let mut app_state = AppState::new();
    app_state.workers.watch_interval = std::time::Duration::from_millis(5);
    app_state.open_dir(Side::Left, dir.clone(), Some("notes.txt".as_ref()));

    // Made behind fm84's back, and found without a key press.
    std::fs::write(dir.join("new.txt"), "").unwrap();
    let started = std::time::Instant::now();
    while !app_state.left.children.iter().any(|item| item.name_full == "new.txt") {
        assert!(started.elapsed() < std::time::Duration::from_secs(10), "the change was never seen");
        std::thread::sleep(std::time::Duration::from_millis(5));
        app_state.poll_watchers();
        app_state.refresh_stale_panels();
    }

    // Without waiting: the name at once, the rest when ready.
    app_state.workers.detail_wait = std::time::Duration::ZERO;
    app_state.show_preview = true;
    let at = app_state.left.children.iter().position(|item| item.name_full == "notes.txt");
    app_state.left.state.select(at);
    app_state.cursor_detail = None;
    app_state.refresh_cursor_detail();
    assert_eq!(app_state.cursor_detail.as_ref().unwrap().name, "notes.txt");
    let started = std::time::Instant::now();
    loop {
        app_state.refresh_cursor_detail();
        app_state.refresh_preview();
        let detail = app_state.cursor_detail.as_ref().unwrap();
        let preview = app_state.preview.as_ref().unwrap();
        if !detail.awaiting && !preview.awaiting {
            assert_eq!(detail.size, "5 bytes");
            assert_eq!(preview.lines, ["hello"]);
            break;
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(10), "the details never came");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_click_lands_on_the_icon_it_looks_like() {
    // Seven icons, each a glyph plus a space, after the strip's leading space -
    // the layout drive_strip really produces.
    let slots: Vec<(u16, u16)> = (0..7).map(|i| (1 + i * 2, 2)).collect();

    assert_eq!(slot_at(&slots, 0), None); // the opening space
    assert_eq!(slot_at(&slots, 1), Some(0)); // first glyph
    assert_eq!(slot_at(&slots, 2), Some(0)); // the space that goes with it
    assert_eq!(slot_at(&slots, 3), Some(1));
    assert_eq!(slot_at(&slots, 13), Some(6)); // last icon
    assert_eq!(slot_at(&slots, 14), Some(6));
    assert_eq!(slot_at(&slots, 15), None); // past the end, where the label goes
    assert_eq!(slot_at(&slots, 200), None);

    // Every column of every slot maps back to that slot, without overlap - a
    // gap or overlap here means a click landing one icon off.
    for (index, &(start, width)) in slots.iter().enumerate() {
        for offset in start..start + width {
            assert_eq!(slot_at(&slots, offset), Some(index), "offset {offset}");
        }
    }

    assert_eq!(slot_at(&[], 1), None);
}

/// A pending reread is dropped when a newer one returns right after. Left
/// waiting, it landed later with the stale directory - a file a copy had just
/// made vanished from the panel, and the watcher, having already reported the
/// change, never did again.
#[test]
fn a_slower_older_listing_does_not_land_over_a_newer_one() {
    use crate::app::listing::{PendingListing, Travel, read_listing};

    let dir = std::env::temp_dir().join(format!("fm84-older-listing-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("old"), "").unwrap();
    let mut app_state = AppState::new();
    app_state.open_dir(Side::Left, dir.clone(), None);

    // A reread delayed on a slow disk, which saw only "old".
    let older = read_listing(&dir, &app_state.options, None);
    let (sender, answer) = std::sync::mpsc::channel();
    app_state.left.listing = Some(PendingListing {
        dir: dir.clone(),
        navigate: false,
        select: None,
        tab: None,
        travel: Travel::Stay,
        answer,
        _stop: Default::default(),
        restore_flat: None,
        then_select: None,
    });

    std::fs::write(dir.join("new"), "").unwrap();
    app_state.reload_panel(Side::Left, None);
    assert!(app_state.left.listing.is_none(), "the older one is no longer waited for");

    let _ = sender.send(older);
    app_state.poll_listings();
    let names: Vec<&str> = app_state.left.children.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(names, ["..", "new", "old"]);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Ctrl+B on a slow tree: Esc before it arrives leaves the panel as it was, not
/// marked flat over a normal listing.
#[test]
fn a_flat_listing_given_up_on_leaves_the_panel_as_it_was() {
    let dir = std::env::temp_dir().join(format!("fm84-flat-cancel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    let mut app_state = AppState::new();
    app_state.open_dir(Side::Left, dir.clone(), None);
    app_state.active_side = Side::Left;

    let (_sender, answer) = std::sync::mpsc::channel();
    app_state.left.flat = Some(crate::app::Flat {
        dir: dir.clone(),
        feed: None,
        kind: crate::app::FeedKind::Found,
    });
    app_state.left.listing = Some(crate::app::PendingListing {
        dir: dir.clone(),
        navigate: false,
        select: None,
        tab: None,
        travel: crate::app::Travel::Stay,
        answer,
        _stop: Default::default(),
        restore_flat: Some(None),
        then_select: None,
    });
    app_state.cancel_listing(Side::Left);
    assert!(app_state.left.flat.is_none());

    // As Ctrl+B leaves it before the walk returns.
    app_state.workers.listing_wait = std::time::Duration::ZERO;
    app_state.toggle_flat();
    if app_state.panel_busy(Side::Left) {
        assert_eq!(app_state.left.listing.as_ref().and_then(|pending| pending.restore_flat.clone()), Some(None));
        app_state.cancel_listing(Side::Left);
        assert!(app_state.left.flat.is_none());
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Quick search in Ctrl+B's flat view, whose entries are relative paths: typing
/// a file's own name finds it at any depth - and the start of its path still
/// does, as before.
#[test]
fn quick_search_in_a_flat_view_finds_a_file_by_its_own_name() {
    let dir = std::env::temp_dir().join(format!("fm84-flat-search-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::create_dir_all(dir.join("other")).unwrap();
    std::fs::write(dir.join("sub").join("zebra.txt"), "z").unwrap();
    std::fs::write(dir.join("other").join("apple.txt"), "a").unwrap();
    let mut app_state = AppState::new();
    app_state.open_dir(Side::Left, dir.clone(), None);
    app_state.active_side = Side::Left;
    app_state.toggle_flat();
    let started = std::time::Instant::now();
    while app_state.panel_busy(Side::Left) && started.elapsed() < std::time::Duration::from_secs(5) {
        std::thread::sleep(std::time::Duration::from_millis(5));
        app_state.poll_listings();
    }
    let on = |app_state: &AppState| app_state.left.state.selected().map(|at| app_state.left.children[at].name_full.clone());
    let names: Vec<String> = app_state.left.children.iter().map(|item| item.name_full.clone()).collect();

    for c in "zeb".chars() {
        app_state.search_add_char(c);
    }
    let by_name = on(&app_state);
    app_state.search_clear();
    for c in "oth".chars() {
        app_state.search_add_char(c);
    }
    let by_path = on(&app_state);
    std::fs::remove_dir_all(&dir).unwrap();

    let zebra = format!("sub{}zebra.txt", std::path::MAIN_SEPARATOR);
    assert!(names.contains(&zebra), "named by the path below: {names:?}");
    assert_eq!(by_name, Some(zebra), "found by its own name");
    assert_eq!(by_path, Some(format!("other{}apple.txt", std::path::MAIN_SEPARATOR)), "and by the start of its path");
}

/// F11's download origin turned on while the detail thread still answers
/// what was asked without it: that answer is passed over for the one asked
/// since, so the address shows without the cursor having to move.
#[cfg(target_os = "linux")]
#[test]
fn a_detail_asked_before_the_origin_was_wanted_is_passed_over() {
    use std::os::unix::ffi::OsStrExt;
    let dir = std::env::temp_dir().join(format!("fm84-origin-race-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("paper.pdf");
    std::fs::write(&file, "x").unwrap();
    let (c_path, c_name, value) = (std::ffi::CString::new(file.as_os_str().as_bytes()).unwrap(), std::ffi::CString::new("user.xdg.origin.url").unwrap(), b"https://example.com/paper.pdf");
    // SAFETY: both strings are NUL-terminated, and the value is as long as the
    // size passed.
    if unsafe { libc::setxattr(c_path.as_ptr(), c_name.as_ptr(), value.as_ptr().cast(), value.len(), 0) } != 0 {
        std::fs::remove_dir_all(&dir).unwrap();
        return;
    }

    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.open_dir(Side::Left, dir.clone(), Some("paper.pdf".as_ref()));
    // Asked without the origin, and its answer left waiting; then the option
    // on, and asked again.
    app_state.workers.detail_worker.ask((file.clone(), false, false));
    std::thread::sleep(std::time::Duration::from_millis(100));
    app_state.options.download_origin = true;
    app_state.cursor_detail = None;
    app_state.refresh_cursor_detail();
    let started = std::time::Instant::now();
    while app_state.cursor_detail.as_ref().unwrap().awaiting {
        assert!(started.elapsed() < std::time::Duration::from_secs(10), "the details never came");
        app_state.refresh_cursor_detail();
    }
    assert_eq!(app_state.cursor_detail.as_ref().unwrap().origin.as_deref(), Some("https://example.com/paper.pdf"));
    std::fs::remove_dir_all(&dir).unwrap();
}
