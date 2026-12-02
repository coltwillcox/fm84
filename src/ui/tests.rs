use super::*;

/// The branch follows the path, and goes first when the path needs room; user
/// and host sit by the logo while they fit.
#[test]
fn the_branch_after_the_path_and_who_by_the_logo() {
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.left.dir = PathBuf::from("/home/colt/fm84");
    app_state.left.branch = Some("main".to_string());
    app_state.user_at_host = ("colt@laserbeak".to_string(), false);
    let row = |width: u16, y: u16, app_state: &mut AppState| {
        let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(width, 30)).unwrap();
        render_ui(&mut terminal, app_state);
        (0..width).map(|x| terminal.backend().buffer()[(x, y)].symbol().to_string()).collect::<String>()
    };

    let path_bar = row(100, 3, &mut app_state);
    assert!(path_bar.contains(&format!("/home/colt/fm84 ─ {ICON_BRANCH} main ─")), "{path_bar}");
    let top = row(100, 0, &mut app_state);
    assert!(top.contains(&format!("{} ─ colt@laserbeak ─", logo_icon(IconStyle::NerdFont))), "{top}");
    app_state.options.icon_style = IconStyle::Plain;
    assert!(row(100, 3, &mut app_state).contains("/home/colt/fm84 ─ git:main ─"));

    // Too narrow for both: the path stays, and the branch and user@host go.
    let narrow = row(44, 3, &mut app_state);
    assert!(!narrow.contains("git:main"), "{narrow}");
    assert!(!row(44, 0, &mut app_state).contains("colt@"));
}

/// A tab is clicked where drawn, and a long name is shortened.
#[test]
fn tabs_are_drawn_and_clicked_where_they_are() {
    assert_eq!(tab_label(Path::new("/")), "/");
    assert_eq!(tab_label(Path::new("/home/colt/src")), "src");
    assert_eq!(tab_label(Path::new("/tmp/a-rather-long-directory-name")), "a-rather-long-d…");

    let mut app_state = AppState::new();
    app_state.active_side = Side::Left;
    app_state.left.dir = "/tmp/b".into();
    app_state.left.tabs = crate::app::Tabs::new(vec!["/a".into(), "/tmp/b".into()], 1);
    app_state.left.tabs.strip = tab_strip(&app_state, Side::Left, Rect::new(0, 1, 40, 1)).1;

    // " " then " a " then " b ".
    assert_eq!(app_state.tab_at(0, 1), None);
    assert_eq!(app_state.tab_at(1, 1), Some((Side::Left, StripHit::Item(0))));
    assert_eq!(app_state.tab_at(3, 1), Some((Side::Left, StripHit::Item(0))));
    assert_eq!(app_state.tab_at(4, 1), Some((Side::Left, StripHit::Item(1))));
    assert_eq!(app_state.tab_at(7, 1), None);
    assert_eq!(app_state.tab_at(4, 0), None);
}

/// Too many drives for their half: a window onto them, with arrows only while
/// there is more that way, and every click mapped to what is drawn beneath.
#[test]
fn a_crowded_drive_strip_scrolls() {
    use crate::fs_ops::{Mount, MountKind};
    let mut app_state = AppState::new();
    app_state.options.icon_style = IconStyle::Plain;
    app_state.left.dir = "/".into();
    app_state.mounts = (0..12)
        .map(|index| Mount {
            path: format!("/mnt/{index}").into(),
            label: format!("d{index}"),
            kind: MountKind::Disk,
            encrypted: false,
            full: false,
        })
        .collect();
    let area = Rect::new(0, 0, 30, 1);
    let lay = |app_state: &mut AppState, area: Rect| app_state.drive_strips[Side::Left] = drive_strip(app_state, Side::Left, area).1;

    // Plain icons take five columns a slot: 30, minus 4 for arrows, holds 5.
    lay(&mut app_state, area);
    let strip = &app_state.drive_strips[Side::Left];
    assert_eq!((strip.first, strip.visible), (0, 5));
    assert_eq!(strip.hits.first(), Some(&StripHit::Item(0)));
    assert_eq!(strip.hits.last(), Some(&StripHit::Forward));
    assert_eq!(app_state.drive_at(1, 0), None); // no back arrow yet
    assert_eq!(app_state.drive_at(2, 0), Some((Side::Left, StripHit::Item(0))));
    assert_eq!(app_state.drive_at(27, 0), Some((Side::Left, StripHit::Forward)));

    // A page along: the back arrow appears, the icons staying in place.
    app_state.scroll_drive_strip(Side::Left, true);
    lay(&mut app_state, area);
    assert_eq!(app_state.drive_at(0, 0), Some((Side::Left, StripHit::Back)));
    assert_eq!(app_state.drive_at(2, 0), Some((Side::Left, StripHit::Item(5))));

    // At the end, no forward arrow.
    app_state.scroll_drive_strip(Side::Left, true);
    lay(&mut app_state, area);
    assert_eq!(app_state.drive_strips[Side::Left].first, 7);
    assert!(!app_state.drive_strips[Side::Left].hits.contains(&StripHit::Forward));

    // Room for all: no arrows, the old layout.
    lay(&mut app_state, Rect::new(0, 0, 80, 1));
    assert_eq!(app_state.drive_strips[Side::Left].first, 0);
    assert_eq!(app_state.drive_at(1, 0), Some((Side::Left, StripHit::Item(0))));
}

/// A file name can hold anything but '/' and NUL - an escape sequence, a tab, a
/// bell - and widgets pass text to the terminal as is. None of it may reach a
/// cell: not in the row, the detail lines, the preview, the status bar, or a
/// popup naming the entry.
#[test]
fn a_hostile_name_never_reaches_the_terminal() {
    let dir = std::env::temp_dir().join(format!("fm84-hostile-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let nasty = "a\u{1b}[41;97mHACKED\u{1b}[0m\tbell\u{7}.txt";
    std::fs::write(dir.join(nasty), "contents").unwrap();

    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.show_preview = true;
    app_state.open_dir(Side::Left, dir.clone(), Some(nasty.as_ref()));
    app_state.refresh_cursor_detail();
    app_state.refresh_preview();
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(120, 30)).unwrap();

    let mut clean = |app_state: &mut AppState, what: &str| {
        render_ui(&mut terminal, app_state);
        let dirty: Vec<String> = terminal.backend().buffer().content().iter().filter(|cell| cell.symbol().chars().any(char::is_control)).map(|cell| format!("{:?}", cell.symbol())).collect();
        assert!(dirty.is_empty(), "{what} drew {dirty:?}");
    };

    clean(&mut app_state, "the panel");

    app_state.dialog = Some(Dialog::Delete {
        items: vec![(dir.join(nasty), false)],
        to_trash: true,
    });
    clean(&mut app_state, "the delete popup");

    let mut input = TextInput::new();
    input.set(nasty.to_string());
    app_state.dialog = Some(Dialog::Rename(input));
    clean(&mut app_state, "the rename field");
    let mut input = TextInput::new();
    input.set(nasty.to_string());
    app_state.dialog = Some(Dialog::Prompt(crate::app::PromptKind::GoTo, input));
    clean(&mut app_state, "the go to field");
    app_state.dialog = None;

    app_state.error = Some(format!("No such file or directory: {nasty}"));
    clean(&mut app_state, "the error popup");

    std::fs::remove_dir_all(&dir).unwrap();
}

/// Every field being typed into is drawn like a rename, in the same colours,
/// with the terminal cursor in it - or, for Classic, its cell reversed. The
/// marks that located it never reach the terminal.
#[test]
fn every_input_field_wears_the_rename_colours() {
    use crate::app::PromptKind;
    use crate::options::CursorShape;
    use ratatui::backend::Backend;
    // A file for F2 to rename.
    let dir = std::env::temp_dir().join(format!("fm84-input-fields-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("file.txt"), "").unwrap();
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.active_side = Side::Left;
    app_state.open_dir(Side::Left, dir.clone(), Some("file.txt".as_ref()));
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
    let typed = || {
        let mut input = TextInput::new();
        input.set("typed".to_string());
        input
    };
    let dialogs: Vec<(&str, Dialog)> = vec![
        ("F2", Dialog::Rename(typed())),
        ("F7", Dialog::Create { is_dir: true, input: typed() }),
        (
            "F5",
            Dialog::Transfer {
                sources: vec![(std::path::PathBuf::from("/a"), false)],
                is_copy: true,
                input: typed(),
                opened_with: String::new(),
                default: std::path::PathBuf::from("/b"),
                join: false,
            },
        ),
        (
            "Ctrl+Shift+F5",
            Dialog::Symlink {
                sources: vec![(std::path::PathBuf::from("/a"), false)],
                input: typed(),
                opened_with: String::new(),
                default: std::path::PathBuf::from("/b"),
                hard: false,
            },
        ),
        (
            "Alt+P",
            Dialog::Pack(Box::new(crate::app::PackForm {
                sources: vec![(std::path::PathBuf::from("/a"), false)],
                input: typed(),
                base: "a".into(),
                dir: std::path::PathBuf::from("/"),
                dir_shown: "/".to_string(),
                focus: 0,
                level: crate::fs_ops::PackLevel::Normal,
                separate: false,
                move_after: false,
                leave_out: TextInput::new(),
                password: TextInput::new(),
                again: TextInput::new(),
            })),
        ),
        ("+", Dialog::Prompt(PromptKind::Select, typed())),
        ("Ctrl+L", Dialog::Prompt(PromptKind::GoTo, typed())),
        ("Options", Dialog::Options { editing: Some(typed()) }),
    ];
    let reversed = |terminal: &Terminal<ratatui::backend::TestBackend>| terminal.backend().buffer().content().iter().filter(|cell| cell.modifier.contains(Modifier::REVERSED) && cell.bg == palette().rename_background).count();
    let marked = |terminal: &Terminal<ratatui::backend::TestBackend>| {
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .any(|cell| cell.modifier.intersects(FIELD_CURSOR | EDITOR_CURSOR | crate::app::CURSOR_AFTER | crate::app::PAST_END))
    };
    for (what, dialog) in dialogs {
        app_state.dialog = Some(dialog);
        for shape in [CursorShape::Bar, CursorShape::Classic] {
            app_state.options.cursor = shape;
            render_ui(&mut terminal, &mut app_state);
            assert!(!marked(&terminal), "{what}, {shape:?}: a mark reached the terminal");
            if shape == CursorShape::Classic {
                assert_eq!(reversed(&terminal), 1, "{what}: no cursor in the rename colours");
            } else {
                // Right after the typed text.
                let at = terminal.backend_mut().get_cursor_position().unwrap();
                let last = &terminal.backend().buffer()[(at.x - 1, at.y)];
                assert_eq!((last.symbol(), last.bg), ("d", palette().rename_background), "{what}: the cursor is not after the text");
                assert_eq!(reversed(&terminal), 0, "{what}: a cell reversed as well");
            }
            let text = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .filter(|cell| cell.bg == palette().rename_background && cell.fg == palette().selected_foreground && !cell.modifier.contains(Modifier::REVERSED))
                .count();
            assert!(text >= "typed".len() - 1, "{what}: typed text not in the rename colours");
        }
    }
    app_state.open_find_files();
    render_ui(&mut terminal, &mut app_state);
    assert_eq!(reversed(&terminal), 1, "Alt+F7");
    app_state.open_history();
    app_state.dialog_input().unwrap().set("typed".to_string());
    render_ui(&mut terminal, &mut app_state);
    assert_eq!(reversed(&terminal), 1, "Alt+Down");
    assert!(!marked(&terminal), "Alt+Down: a mark reached the terminal");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Every popup is one width, and no taller than the panels, leaving the bars
/// above and below alone. F11 and F1 scroll within that.
#[test]
fn popups_share_a_width_and_keep_to_the_panels() {
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
    // The popup titled `title`: its left edge, width, and top and bottom rows.
    let frame = |terminal: &Terminal<ratatui::backend::TestBackend>, title: &str| {
        let buffer = terminal.backend().buffer();
        let rows: Vec<String> = (0..buffer.area.height).map(|y| (0..buffer.area.width).map(|x| buffer[(x, y)].symbol()).collect()).collect();
        let top = rows.iter().position(|row| row.contains(title)).unwrap_or_else(|| panic!("{title} not drawn"));
        // The corners either side of the title: on a full-height popup the
        // screen's own corners share that row.
        let chars: Vec<char> = rows[top].chars().collect();
        let at = rows[top].find(title).map(|byte| rows[top][..byte].chars().count()).unwrap();
        let left = chars[..at].iter().rposition(|&c| c == '┌').unwrap();
        let right = at + chars[at..].iter().position(|&c| c == '┐').unwrap();
        let bottom = (top..rows.len()).find(|&y| rows[y].chars().nth(left) == Some('└')).unwrap();
        (left, right - left + 1, top, bottom)
    };
    app_state.open_history();
    let history = app_state.dialog.take().unwrap();
    let mut input = TextInput::new();
    input.set("/b".to_string());
    let dialogs = vec![
        (" Help/About ", Dialog::Help),
        (" Create Directory ", Dialog::Create { is_dir: true, input: TextInput::new() }),
        (
            " Copy file ",
            Dialog::Transfer {
                sources: vec![(PathBuf::from("/a"), false)],
                is_copy: true,
                input,
                opened_with: String::new(),
                default: PathBuf::from("/b"),
                join: false,
            },
        ),
        (
            " Pack file ",
            Dialog::Pack(Box::new(crate::app::PackForm {
                sources: vec![(PathBuf::from("/a"), false)],
                input: TextInput::new(),
                base: "a".into(),
                dir: std::path::PathBuf::from("/"),
                dir_shown: "/".to_string(),
                focus: 1,
                level: crate::fs_ops::PackLevel::Best,
                separate: true,
                move_after: false,
                leave_out: TextInput::new(),
                password: TextInput::new(),
                again: TextInput::new(),
            })),
        ),
        (" Options ", Dialog::Options { editing: None }),
        (
            " Delete: ",
            Dialog::Delete {
                items: vec![(PathBuf::from("/a"), false)],
                to_trash: false,
            },
        ),
        (" Unsaved Changes ", Dialog::SaveChanges { then_quit: false }),
        (" Bookmarks ", Dialog::Bookmarks { list: vec![PathBuf::from("/a")], index: 0 }),
        (" Mixtapes ", Dialog::Mixtapes(Box::new(crate::app::MixtapeList { index: 0, naming: None }))),
        (" Directory History ", history),
        (
            " User Menu ",
            Dialog::UserMenu(Box::new(crate::app::UserMenu {
                entries: vec![crate::options::MenuEntry {
                    label: "Disk use".to_string(),
                    command: "du -sh {files}".to_string(),
                }],
                index: 0,
                file: None,
            })),
        ),
        (
            " Rename 2 Entries ",
            Dialog::MultiRename(Box::new(crate::app::MultiRename::new(
                ["a.txt", "b.txt"]
                    .iter()
                    .map(|name| crate::app::RenameEntry {
                        path: PathBuf::from("/").join(name),
                        old: name.to_string(),
                        readable: true,
                        meta: Default::default(),
                    })
                    .collect(),
            ))),
        ),
        (
            " Open a With ",
            Dialog::OpenWith(Box::new(crate::app::OpenWith {
                path: PathBuf::from("/a"),
                openers: vec![crate::opener::Opener {
                    label: "System default".to_string(),
                    detail: String::new(),
                    launch: crate::opener::Launch::Default,
                    terminal: false,
                }],
                index: 0,
            })),
        ),
    ];
    let mut widths = Vec::new();
    for (title, dialog) in dialogs {
        app_state.dialog = Some(dialog);
        render_ui(&mut terminal, &mut app_state);
        let (left, width, top, bottom) = frame(&terminal, title);
        widths.push((title, left, width));
        // Three top bar rows and the path bar above the panels; the status bar
        // and three key rows below.
        assert!(top >= 4 && bottom <= 30 - 5, "{title} runs from row {top} to {bottom}");
        let screen: String = terminal.backend().buffer().content().iter().map(|cell| cell.symbol()).collect();
        if title == " Options " {
            assert!(screen.contains(&format!(" 1/{} ", OPTION_ROWS.len())), "F11 does not say it scrolls");
        }
        if title == " Help/About " {
            assert!(screen.contains(" 1-"), "F1 does not say it scrolls");
        }
    }
    assert!(widths.iter().all(|&(_, left, width)| (left, width) == (widths[0].1, widths[0].2)), "{widths:?}");

    // Scrolled past its end, F1 stops with its last line at the bottom.
    app_state.dialog = Some(Dialog::Help);
    app_state.help_scroll = usize::MAX;
    render_ui(&mut terminal, &mut app_state);
    let screen: String = terminal.backend().buffer().content().iter().map(|cell| cell.symbol()).collect();
    let help = help_lines(&Default::default());
    // The last line that stays put: INSERT COIN, last of all, blinks.
    let last = help.iter().rev().find(|(text, kind)| *kind != HelpLine::Coin && !text.trim().is_empty()).unwrap();
    assert!(screen.contains(last.0.trim()), "F1's last line");
    assert!(screen.contains(" About "), "the About heading");
    assert!(screen.contains(&format!("v{}", env!("CARGO_PKG_VERSION"))), "F1's About");
    // Counted in rows: a line too wide for the popup takes more.
    let rows = app_state.drawn.help_rows.unwrap();
    assert!(rows >= help.len());
    assert!(screen.contains(&format!("-{rows}/{rows} ")), "F1's corner");
}

/// With the cursor at the end, a directory being renamed reads `[doc]` and a
/// typed path ends where it ends: the terminal cursor sits on what follows,
/// with no space inserted. Classic's cursor is a cell, and has one.
#[test]
fn nothing_is_added_past_the_end_for_the_cursor() {
    use crate::options::CursorShape;
    let dir = std::env::temp_dir().join(format!("fm84-past-end-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("doc")).unwrap();
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.active_side = Side::Left;
    app_state.open_dir(Side::Left, dir.clone(), Some("doc".as_ref()));
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
    let screen = |terminal: &Terminal<ratatui::backend::TestBackend>| terminal.backend().buffer().content().iter().map(|cell| cell.symbol()).collect::<String>();
    let typed = |text: &str| {
        let mut input = TextInput::new();
        input.set(text.to_string());
        input
    };

    app_state.dialog = Some(Dialog::Rename(typed("doc")));
    render_ui(&mut terminal, &mut app_state);
    assert!(screen(&terminal).contains("[doc]"), "F2 on a directory");
    app_state.options.cursor = CursorShape::Classic;
    render_ui(&mut terminal, &mut app_state);
    assert!(screen(&terminal).contains("[doc ]"), "Classic's cursor has a cell");

    app_state.options.cursor = CursorShape::Bar;
    app_state.dialog = Some(Dialog::Prompt(PromptKind::GoTo, typed("/somewhere")));
    render_ui(&mut terminal, &mut app_state);
    assert!(screen(&terminal).contains("/somewhere ─"), "Ctrl+L");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The editor's cursor is the terminal's, on the character it precedes; a
/// prompt over the editor takes it, since typing goes there. Classic paints the
/// cell instead, in its usual colours.
#[test]
fn the_editor_cursor_gives_way_to_a_prompt() {
    use crate::options::CursorShape;
    use ratatui::backend::Backend;
    let file = std::env::temp_dir().join(format!("fm84-editor-cursor-{}.txt", std::process::id()));
    std::fs::write(&file, "hello\n").unwrap();
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.open_editor(file.clone()).unwrap();
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();

    render_ui(&mut terminal, &mut app_state);
    let in_editor = terminal.backend_mut().get_cursor_position().unwrap();
    assert_eq!(terminal.backend().buffer()[in_editor].symbol(), "h");

    app_state.open_prompt(crate::app::PromptKind::Find);
    app_state.dialog_input().unwrap().set("he".to_string());
    render_ui(&mut terminal, &mut app_state);
    let at = terminal.backend_mut().get_cursor_position().unwrap();
    let last = &terminal.backend().buffer()[(at.x - 1, at.y)];
    assert_eq!((last.symbol(), last.bg), ("e", palette().rename_background), "the prompt has the cursor");

    app_state.dialog = None;
    app_state.options.cursor = CursorShape::Classic;
    render_ui(&mut terminal, &mut app_state);
    let cell = &terminal.backend().buffer()[in_editor];
    assert_eq!((cell.symbol(), cell.bg), ("h", palette().selected_background));
    std::fs::remove_file(&file).unwrap();
}

/// Ctrl+L types over the active panel's path, on the line above it, leaving the
/// other panel's and the screen's foot alone. A path longer than the room keeps
/// its end, where the typing is, visible.
#[test]
fn go_to_is_typed_over_the_panels_own_path() {
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.left.dir = std::path::PathBuf::from("/left/dir");
    app_state.right.dir = std::path::PathBuf::from("/right/dir");
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(80, 20)).unwrap();
    let row = |terminal: &Terminal<ratatui::backend::TestBackend>, y: u16| -> String {
        let buffer = terminal.backend().buffer();
        (0..buffer.area.width).map(|x| buffer[(x, y)].symbol().to_string()).collect()
    };

    for (side, typed) in [(Side::Left, "/typed/here"), (Side::Right, "/somewhere/else"), (Side::Left, &format!("/{}/end", "long".repeat(30))[..])] {
        app_state.active_side = side;
        let mut input = TextInput::new();
        input.set(typed.to_string());
        app_state.dialog = Some(Dialog::Prompt(PromptKind::GoTo, input));
        render_ui(&mut terminal, &mut app_state);
        let bar = row(&terminal, 3);
        let (left, right) = bar.split_at(bar.find('┬').unwrap());
        let (typed_in, other) = if side.is_left() { (left, right) } else { (right, left) };
        assert!(typed_in.contains(if typed.len() > 40 { "long/end" } else { typed }), "{bar}");
        assert!(other.contains(if side.is_left() { "/right/dir" } else { "/left/dir" }), "{bar}");
        assert!(bar.starts_with("├──") && bar.ends_with("─┤") && bar.chars().count() == 80, "{bar}");
        assert!(!row(&terminal, 19).contains("Go to"));
    }
}

/// The hexdump takes the widest layout its pane fits and never overflows it, at
/// every width from one fitting nothing to one fitting everything.
#[test]
fn hex_preview_fits_the_pane_it_is_given() {
    let bytes: Vec<u8> = (0..=255u8).collect();
    let mut seen = Vec::new();
    for width in 1..100u16 {
        let rows = hex_preview(&bytes, width, 4);
        let widest = rows.iter().map(|row| row.chars().count()).max().unwrap();
        // One column is the space every preview line starts with. The narrowest
        // layout is wider than the narrowest pane, the one case where the text
        // is left to be clipped.
        if width > 1 + crate::viewer::hex_row_width(4, 0) as u16 {
            assert!(widest < width as usize, "{width} columns held a {widest}-column row");
        }
        let bytes_shown: usize = rows.iter().map(|row| row.chars().filter(|c| *c == '|').count()).sum();
        assert_eq!(bytes_shown, 8, "{width}: every row keeps its gutter");
        seen.push((width, widest));
    }
    // Widest first, so a wider pane never shows less.
    assert!(seen.windows(2).all(|pair| pair[0].1 <= pair[1].1), "{seen:?}");
    assert_eq!(hex_preview(&bytes, 100, 4)[0].chars().count(), crate::viewer::hex_row_width(16, 4));
}

#[test]
fn scrolling_sideways_goes_past_what_a_u16_holds() {
    let text = |spans: &[Span<'static>]| spans.iter().map(|span| span.content.as_ref()).collect::<String>();
    let spans = vec![Span::raw("ab"), Span::styled("cdef", style_title())];
    assert_eq!(text(&skip_columns(spans.clone(), 0)), "abcdef");
    assert_eq!(text(&skip_columns(spans.clone(), 3)), "def");
    // The style stays with the rest of its span.
    assert_eq!(skip_columns(spans.clone(), 3)[0].style, style_title());
    assert!(skip_columns(spans, 10).is_empty());

    // Half a wide character becomes a space.
    assert_eq!(text(&skip_columns(vec![Span::raw("界x")], 1)), " x");

    // A minified line, scrolled past 65,535 columns.
    let long = format!("{}END", "x".repeat(70_000));
    assert_eq!(text(&skip_columns(vec![Span::raw(long)], 70_000)), "END");
}

#[test]
fn popup_text_wraps_at_spaces_and_keeps_the_last_line_in_view() {
    assert_eq!(wrap_text("one two three", 7), ["one two", "three"]);
    assert_eq!(wrap_text("short", 20), ["short"]);
    // A word wider than a row is broken inside it.
    assert_eq!(wrap_text("abcdefghij", 4), ["abcd", "efgh", "ij"]);
    assert_eq!(wrap_text("", 4), [""]);
    // Wide characters count as their two columns.
    assert_eq!(wrap_text("界界界", 4), ["界界", "界"]);

    // Twenty rows of names, a destination and the keys, in seven rows: the
    // names give way, and the keys remain.
    let names = (0..60).map(|n| format!("file{n:02}")).collect::<Vec<_>>().join(", ");
    let lines = vec![Line::from(names), Line::from("to: /tmp"), Line::from("Y / Enter - Yes")];
    let blocks = fit_rows(lines.into_iter().map(|line| wrap_line(line, 30)).collect(), 7);
    let rows: Vec<String> = blocks.iter().flatten().map(|line| line.to_string()).collect();
    assert_eq!(rows.len(), 7);
    assert!(rows[4].ends_with('…'), "{rows:?}");
    assert_eq!(rows[5..], ["to: /tmp", "Y / Enter - Yes"]);
}

/// On a wrapped line, each row's matches are marked in place, however far along
/// the line the row is - and only those.
#[test]
fn matches_on_wrapped_rows_are_marked_where_they_fall() {
    let path = std::env::temp_dir().join(format!("fm84-wrap-marks-{}.txt", std::process::id()));
    let words: Vec<String> = (0..40).map(|n| if n % 7 == 3 { "needle".to_string() } else { format!("w{n:02}") }).collect();
    std::fs::write(&path, words.join(" ")).unwrap();
    let mut app_state = AppState::new();
    app_state.open_viewer(path.clone()).unwrap();
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(40, 20)).unwrap();
    render_ui(&mut terminal, &mut app_state);
    app_state.viewer_toggle_wrap();
    app_state.recall.find_term = "needle".to_string();
    app_state.find_shown = true;
    render_ui(&mut terminal, &mut app_state);

    // Every run of marked cells, row by row, reads "needle" - one for each of
    // the line's six.
    let buffer = terminal.backend().buffer().clone();
    let mut marked = Vec::new();
    for y in 0..20 {
        let mut run = String::new();
        for x in 0..40 {
            let cell = &buffer[(x, y)];
            if cell.modifier.contains(Modifier::UNDERLINED) {
                run.push_str(cell.symbol());
            } else if !run.is_empty() {
                marked.push(std::mem::take(&mut run));
            }
        }
        if !run.is_empty() {
            marked.push(run);
        }
    }
    assert_eq!(marked, vec!["needle"; 6]);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn centered_sits_in_the_middle_and_never_overflows() {
    let area = Rect::new(10, 5, 80, 20);
    assert_eq!(centered(area, 40, 20), Rect::new(30, 5, 40, 20));
    assert_eq!(centered(area, 80, 10), Rect::new(10, 10, 80, 10));
    // Larger than the area, as a filled image is: clipped, not shifted.
    assert_eq!(centered(area, 200, 90), area);
    // An odd leftover puts the extra column on the right.
    assert_eq!(centered(area, 79, 20).x, 10);
}

/// An editor on a file of `lines` numbered lines, and a terminal to draw it on.
/// The file is removed when the test is done.
fn editor_on(name: &str, lines: usize) -> (AppState, Terminal<ratatui::backend::TestBackend>, std::path::PathBuf) {
    let path = std::env::temp_dir().join(format!("fm84-{name}-{}.txt", std::process::id()));
    let text: String = (1..=lines).map(|n| format!("{n}\n")).collect();
    std::fs::write(&path, text).unwrap();
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.open_editor(path.clone()).unwrap();
    let terminal = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
    (app_state, terminal, path)
}

#[test]
fn deleting_everything_from_the_bottom_of_a_long_file_draws() {
    let (mut app_state, mut terminal, path) = editor_on("select-all", 100);
    render_ui(&mut terminal, &mut app_state);
    // Ctrl+A scrolls to the end; Backspace then leaves one line. The scroll
    // used to stay where Ctrl+A put it, and the next frame sliced the lines
    // with start past end.
    app_state.editor_select_all();
    app_state.editor_backspace();
    render_ui(&mut terminal, &mut app_state);
    let state = app_state.editor().unwrap();
    assert_eq!(state.lines, [""]);
    assert_eq!(state.scroll_offset, 0);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn a_long_paste_leaves_the_cursor_on_screen() {
    let (mut app_state, mut terminal, path) = editor_on("paste", 3);
    render_ui(&mut terminal, &mut app_state);
    let pasted: String = (0..200).map(|n| format!("pasted {n}\n")).collect();
    app_state.editor_insert_text(&pasted);
    render_ui(&mut terminal, &mut app_state);
    let state = app_state.editor().unwrap();
    let height = app_state.drawn.editor_viewport_height;
    assert!(state.cursor_line >= state.scroll_offset && state.cursor_line < state.scroll_offset + height);
    std::fs::remove_file(path).unwrap();
}

/// Scrolled to the end and then given more room, F1 and the diff clamp to the
/// new room: the first key back up moves them.
#[test]
fn scrolling_keeps_to_the_room_there_is() {
    let mut app_state = AppState::new();
    app_state.options = Options::default();

    // F1, scrolled to the end of a short screen, then the screen grows.
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
    app_state.dialog = Some(Dialog::Help);
    app_state.help_scroll = usize::MAX;
    render_ui(&mut terminal, &mut app_state);
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(100, 50)).unwrap();
    render_ui(&mut terminal, &mut app_state);
    assert_eq!(app_state.help_scroll, app_state.drawn.help_rows.unwrap() - app_state.drawn.help_room, "F1 past its end");

    // A diff whose last difference is near the end: jumping there stops with
    // the last row at the bottom, not past it.
    app_state.dialog = None;
    let left: Vec<String> = (0..100).map(|n| n.to_string()).collect();
    let mut right = left.clone();
    right[98] = "changed".to_string();
    app_state.screen = Screen::Diff(crate::diff::DiffState::new(PathBuf::from("/a"), PathBuf::from("/b"), left, right));
    render_ui(&mut terminal, &mut app_state);
    let Screen::Diff(state) = &app_state.screen else { unreachable!() };
    assert_eq!(state.scroll_offset, state.rows.len() - app_state.drawn.diff_viewport_height, "the diff past its end");
}

/// A diff of two long paths in a narrow window shows each one's end - the file
/// name - with "..." where the rest was cut. The "..." used to be laid over a
/// path already filling its column, pushing the name's last three characters
/// off the edge.
#[test]
fn the_diff_header_keeps_the_end_of_a_long_path() {
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    let deep = "/home/user/projects/somewhere/rather/deep/inside";
    let (left, right) = (PathBuf::from(format!("{deep}/left_name.txt")), PathBuf::from(format!("{deep}/right_name.txt")));
    app_state.screen = Screen::Diff(crate::diff::DiffState::new(left, right, vec!["a".to_string()], vec!["b".to_string()]));
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(60, 20)).unwrap();
    render_ui(&mut terminal, &mut app_state);
    let buffer = terminal.backend().buffer();
    let rows: Vec<String> = (0..buffer.area.height).map(|y| (0..buffer.area.width).map(|x| buffer[(x, y)].symbol().to_string()).collect()).collect();
    let header = rows.iter().find(|row| row.contains("...") && row.contains("_name")).expect("the paths are cut short");
    assert!(header.contains("left_name.txt") && header.contains("right_name.txt"), "{header}");
}

/// The cells of the scroll bar thumbs, by column and row, and which thumb each
/// belongs to. All are in the title colour.
fn thumb_cells(terminal: &Terminal<ratatui::backend::TestBackend>) -> Vec<(u16, u16, &'static str)> {
    let buffer = terminal.backend().buffer();
    let area = buffer.area;
    let cells: Vec<(u16, u16, &'static str)> = (area.y..area.bottom())
        .flat_map(|y| (area.x..area.right()).map(move |x| (x, y)))
        .filter_map(|(x, y)| {
            let (down, along) = ScrollBarStyle::Heavy.thumbs();
            [down, along].into_iter().find(|&thumb| buffer[(x, y)].symbol() == thumb).map(|thumb| (x, y, thumb))
        })
        .collect();
    for &(x, y, _) in &cells {
        assert_eq!(buffer[(x, y)].fg, crate::display::palette().title, "the thumb at {x},{y}");
    }
    cells
}

/// F3 and F4 have scroll bars in their borders, down the right for lines and
/// along the bottom for columns, only when the content overflows - and no
/// horizontal one in a wrapped view, where nothing overflows.
#[test]
fn the_viewer_and_the_editor_show_scroll_bars_when_there_is_more() {
    let dir = std::env::temp_dir().join(format!("fm84-scroll-bars-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let short = dir.join("short.txt");
    std::fs::write(&short, "one\ntwo\n").unwrap();
    let tall = dir.join("tall.txt");
    std::fs::write(&tall, (1..=200).map(|n| format!("{n}\n")).collect::<String>()).unwrap();
    let wide = dir.join("wide.txt");
    std::fs::write(&wide, "x".repeat(500)).unwrap();

    let (width, height) = (80, 24);
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    let mut shown = |app_state: &mut AppState| {
        render_ui(&mut terminal, app_state);
        thumb_cells(&terminal)
    };

    for edit in [false, true] {
        let open = |app_state: &mut AppState, path: &PathBuf| {
            if edit {
                app_state.open_editor(path.clone()).unwrap();
            } else {
                app_state.open_viewer(path.clone()).unwrap();
            }
        };
        open(&mut app_state, &short);
        assert_eq!(shown(&mut app_state), [], "everything fits (edit: {edit})");

        // Tall: a one-column thumb, at the top of its track.
        open(&mut app_state, &tall);
        let cells = shown(&mut app_state);
        assert!(!cells.is_empty(), "edit: {edit}");
        let column = cells[0].0;
        assert!(cells.iter().all(|&(x, _, thumb)| x == column && thumb == ScrollBarStyle::Heavy.thumbs().0), "one column: {cells:?}");
        let top = cells.iter().map(|&(_, y, _)| y).min().unwrap();
        // Scrolled to the end, the thumb is at the bottom of its track.
        if edit {
            app_state.editor_mut().unwrap().cursor_line = 199;
        } else {
            app_state.viewer_end();
        }
        let bottom = shown(&mut app_state).iter().map(|&(_, y, _)| y).max().unwrap();
        assert!(bottom > top + 10, "moved down: {top} to {bottom}");

        // Wide: a one-row thumb.
        open(&mut app_state, &wide);
        let cells = shown(&mut app_state);
        assert!(!cells.is_empty(), "edit: {edit}");
        let row = cells[0].1;
        assert!(cells.iter().all(|&(_, y, thumb)| y == row && thumb == ScrollBarStyle::Heavy.thumbs().1), "one row: {cells:?}");
    }

    // Wrapped, the long line fits, and the bar goes.
    app_state.open_viewer(wide).unwrap();
    app_state.viewer_mut().unwrap().wrap = true;
    assert_eq!(shown(&mut app_state), []);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// F11's scroll bar style sets both thumbs' glyphs, stepped through in turn,
/// Heavy first.
#[test]
fn the_scroll_bar_style_from_f11_draws_both_thumbs() {
    let path = std::env::temp_dir().join(format!("fm84-bar-style-{}.txt", std::process::id()));
    std::fs::write(&path, (1..=200).map(|_| format!("{}\n", "x".repeat(300))).collect::<String>()).unwrap();
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    assert_eq!(app_state.options.scroll_bar, ScrollBarStyle::Heavy);
    app_state.open_viewer(path.clone()).unwrap();
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();

    let mut seen = Vec::new();
    for _ in ScrollBarStyle::ALL {
        let style = app_state.options.scroll_bar;
        seen.push(style);
        render_ui(&mut terminal, &mut app_state);
        let buffer = terminal.backend().buffer();
        let drawn = |bar: &crate::scroll_bar::ScrollBar| -> Vec<String> {
            let track = bar.track;
            (track.y..track.bottom()).flat_map(|y| (track.x..track.right()).map(move |x| (x, y))).map(|(x, y)| buffer[(x, y)].symbol().to_string()).collect()
        };
        let (down, along) = style.thumbs();
        for bar in &app_state.drawn.scroll_bars {
            let thumb = if bar.vertical { down } else { along };
            assert!(drawn(bar).iter().any(|symbol| symbol == thumb), "{style:?}: {:?}", drawn(bar));
        }
        assert_eq!(app_state.drawn.scroll_bars.len(), 2, "{style:?}");
        app_state.options.cycle(crate::options::OptionRow::ScrollBars, true);
    }
    assert_eq!(seen, ScrollBarStyle::ALL);
    assert_eq!(app_state.options.scroll_bar, ScrollBarStyle::Heavy, "round to the first again");
    assert_eq!(app_state.options.value(crate::options::OptionRow::ScrollBars), "Heavy ┃━");
    std::fs::remove_file(path).unwrap();
}

/// In a repository, each entry's git status is marked at the far end of its
/// name once git answers; a name too long is cut to keep the mark visible.
#[test]
fn git_marks_sit_at_the_end_of_the_name() {
    let dir = std::env::temp_dir().join(format!("fm84-git-marks-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let run = |arguments: &[&str]| {
        std::process::Command::new("git")
            .arg("-C")
            .arg(&dir)
            .args(["-c", "user.name=fm84", "-c", "user.email=fm84@localhost", "-c", "commit.gpgsign=false"])
            .args(arguments)
            .output()
            .is_ok_and(|output| output.status.success())
    };
    if !run(&["init", "--quiet"]) {
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    let long = format!("{}.txt", "a".repeat(80));
    std::fs::write(dir.join("kept.txt"), "one").unwrap();
    std::fs::write(dir.join(&long), "one").unwrap();
    assert!(run(&["add", "."]) && run(&["commit", "--quiet", "-m", "first"]));
    std::fs::write(dir.join("kept.txt"), "two").unwrap();
    std::fs::write(dir.join(&long), "two").unwrap();
    std::fs::write(dir.join("new.txt"), "").unwrap();

    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.options.column_ext = false;
    app_state.open_dir(Side::Left, dir.clone(), None);
    let started = std::time::Instant::now();
    while app_state.git_status(Side::Left).is_none() {
        assert!(started.elapsed() < std::time::Duration::from_secs(10), "git never answered");
        std::thread::sleep(std::time::Duration::from_millis(5));
        app_state.poll_git_marks();
    }
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(120, 30)).unwrap();
    render_ui(&mut terminal, &mut app_state);
    let buffer = terminal.backend().buffer();
    let rows: Vec<String> = (0..buffer.area.height).map(|y| (0..60).map(|x| buffer[(x, y)].symbol()).collect()).collect();
    // The Name column ends where its separator starts.
    let ends_with = |name: &str, mark: &str| {
        rows.iter().any(|row| {
            let before = row.split('│').nth(1).unwrap_or_default();
            before.contains(name) && before.trim_end().ends_with(&format!(" {mark}"))
        })
    };
    assert!(ends_with("kept.txt", "M"), "{rows:#?}");
    assert!(ends_with("new.txt", "?"), "{rows:#?}");
    assert!(ends_with("aaaa", "M"), "the long name cut for its mark: {rows:#?}");

    // Off in F11: gone after the following reread, and git not asked.
    app_state.options.git_marks = false;
    app_state.reload_panel(Side::Left, None);
    assert!(app_state.git_status(Side::Left).is_none() && app_state.left.git.dir == dir);
    render_ui(&mut terminal, &mut app_state);
    let buffer = terminal.backend().buffer();
    let marked = (0..buffer.area.height).any(|y| {
        let row: String = (0..60).map(|x| buffer[(x, y)].symbol()).collect();
        row.split('│').nth(1).unwrap_or_default().trim_end().ends_with(" M")
    });
    assert!(!marked);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// In Serbian, longer than English: the headings take the room they need, arrow
/// included, and the F-key labels, options and Find files form are drawn whole.
#[test]
fn another_language_fits_where_english_did() {
    crate::i18n::set_language(crate::i18n::Language::Serbian);
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.options.sort_key = SortKey::Size;
    let screen = |app_state: &mut AppState, width: u16, height: u16| {
        let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
        render_ui(&mut terminal, app_state);
        let buffer = terminal.backend().buffer().clone();
        (0..height).map(|y| (0..width).map(|x| buffer[(x, y)].symbol().to_string()).collect::<String>()).collect::<Vec<_>>()
    };

    let rows = screen(&mut app_state, 160, 30);
    let headings = rows.iter().find(|row| row.contains("Ime")).expect("no headings");
    for heading in ["Ekst", "Veličina ↑", "Izmenjeno", "Atributi"] {
        assert!(headings.contains(heading), "{heading} cut in: {headings}");
    }
    let keys = rows.iter().rev().find(|row| row.contains("F1 ")).expect("no F-key bar");
    for label in ["F1 Pomoć", "F5 Kopiraj", "F8 Korpa", "F10 Izlaz", "F12 Prikaz"] {
        assert!(keys.contains(label), "{label} not whole in: {keys}");
    }

    app_state.dialog = Some(Dialog::Options { editing: None });
    let rows = screen(&mut app_state, 100, 60).join("\n");
    assert!(rows.contains("Prikaži skrivene datoteke") && rows.contains("Jezik") && rows.contains("Izgled"), "{rows}");

    app_state.dialog = Some(Dialog::FindFiles(Box::new(crate::app::FindFiles::Asking(crate::app::FindForm::default()))));
    let rows = screen(&mut app_state, 100, 30);
    // The labels in one column, as wide as the widest.
    let form = rows.iter().position(|row| row.contains("Sadrži")).expect("no form") - 1;
    let at = |label: &str| rows[form..].iter().find_map(|row| row.find(label).map(|byte| row[..byte].chars().count())).unwrap_or_else(|| panic!("{label} not drawn"));
    let column = at("Ime ");
    for label in ["Sadrži", "Veličina", "Izmenjeno", "Regex"] {
        assert_eq!(at(label), column, "{label} out of line");
    }
    crate::i18n::set_language(crate::i18n::Language::English);
}

/// Alt+Shift+Enter draws a bar behind each row, sized against the largest
/// entry, and none behind the cursor's. Elsewhere the bars are gone.
#[test]
fn the_space_map_draws_a_bar_behind_each_row() {
    let dir = std::env::temp_dir().join(format!("fm84-space-map-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("big"), vec![0u8; 4000]).unwrap();
    std::fs::write(dir.join("small"), vec![0u8; 1000]).unwrap();
    std::fs::write(dir.join("under"), vec![0u8; 3000]).unwrap();
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.active_side = Side::Left;
    app_state.open_dir(Side::Left, dir.clone(), Some("under".as_ref()));
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
    // The cells of the left panel's `name` row with a bar behind them.
    let bar = |terminal: &Terminal<ratatui::backend::TestBackend>, name: &str| {
        let buffer = terminal.backend().buffer();
        let y = (0..30).find(|&y| (0..50).map(|x| buffer[(x, y)].symbol().to_string()).collect::<String>().contains(name)).expect(name);
        (0..50).filter(|&x| buffer[(x, y)].bg == crate::display::space_bar()).count()
    };

    render_ui(&mut terminal, &mut app_state);
    assert_eq!(bar(&terminal, "big"), 0, "no map until asked for");

    app_state.size_all_dirs();
    render_ui(&mut terminal, &mut app_state);
    let (big, small) = (bar(&terminal, "big"), bar(&terminal, "small"));
    assert!(big > 40, "the largest runs the width: {big}");
    assert_eq!(small, (big + 2) / 4, "a quarter of the largest");
    assert_eq!(bar(&terminal, "under"), 0, "the cursor's row is the cursor's");

    // Elsewhere, the map is not drawn.
    app_state.panel_mut(Side::Left).dir = std::env::temp_dir();
    render_ui(&mut terminal, &mut app_state);
    assert_eq!(bar(&terminal, "big"), 0, "gone with the directory");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Alt+U: entries as blocks sized by their space, counted as drawn; arrows move
/// between them, Enter enters a directory and maps it, Backspace comes back
/// out, and Esc leaves the panel cursor on the chosen block.
#[test]
fn the_space_map_screen_draws_blocks_by_size_and_goes_in_and_out() {
    let dir = std::env::temp_dir().join(format!("fm84-treemap-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("big")).unwrap();
    std::fs::write(dir.join("big").join("inside.bin"), vec![0u8; 60_000]).unwrap();
    std::fs::write(dir.join("medium.txt"), vec![b'x'; 30_000]).unwrap();
    std::fs::write(dir.join("small.txt"), vec![b'x'; 10_000]).unwrap();

    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.active_side = Side::Left;
    let settle = |app_state: &mut AppState| {
        let started = std::time::Instant::now();
        loop {
            app_state.poll_listings();
            app_state.keep_treemap_sized();
            app_state.poll_dir_sizes();
            let counting = !app_state.workers.dir_sizing.is_empty() || !app_state.workers.dir_size_queue.is_empty();
            if !app_state.panel_busy(Side::Left) && !counting && app_state.panel(Side::Left).space_map.as_ref() == Some(&app_state.panel(Side::Left).dir) {
                break;
            }
            assert!(started.elapsed() < std::time::Duration::from_secs(10), "never settled");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    app_state.open_dir(Side::Left, dir.clone(), None);
    while app_state.panel_busy(Side::Left) {
        std::thread::sleep(std::time::Duration::from_millis(5));
        app_state.poll_listings();
    }
    app_state.open_treemap();
    settle(&mut app_state);
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
    let mut draw = |app_state: &mut AppState| {
        render_ui(&mut terminal, app_state);
        let buffer = terminal.backend().buffer();
        (0..30).map(|y| (0..100).map(|x| buffer[(x, y)].symbol()).collect::<String>()).collect::<Vec<_>>().join("\n")
    };
    let screen = draw(&mut app_state);
    assert!(screen.contains("Space map"), "{screen}");
    let name = |app_state: &AppState, tile: crate::treemap::Tile| match tile {
        crate::treemap::Tile::Entry(index) => app_state.left.children[index].name_full.clone(),
        crate::treemap::Tile::Rest(..) => String::new(),
    };
    let names: Vec<String> = app_state.drawn.treemap.iter().map(|&(tile, _)| name(&app_state, tile)).collect();
    assert_eq!(names, ["big", "medium.txt", "small.txt"], "largest first, and nothing for ..");
    let cells = |rect: ratatui::layout::Rect| u32::from(rect.width) * u32::from(rect.height);
    assert!(cells(app_state.drawn.treemap[0].1) > cells(app_state.drawn.treemap[1].1) * 3 / 2);
    assert!(screen.contains("big/") && screen.contains("medium.txt"), "{screen}");

    // The first arrow lands on the largest; Enter enters it.
    app_state.treemap_move(crate::treemap::Direction::Right);
    let chosen = |app_state: &AppState| app_state.left.state.selected().map(|index| app_state.left.children[index].name_full.clone());
    assert_eq!(chosen(&app_state).as_deref(), Some("big"));
    app_state.treemap_enter();
    settle(&mut app_state);
    assert_eq!(app_state.left.dir, dir.join("big"));
    draw(&mut app_state);
    assert_eq!(app_state.drawn.treemap.len(), 1);
    assert!(matches!(app_state.screen, crate::app::Screen::Treemap), "still the map");

    // Out again, onto the one left; with a file chosen, Esc leaves the panel on
    // it.
    app_state.treemap_up();
    settle(&mut app_state);
    draw(&mut app_state);
    assert_eq!(chosen(&app_state).as_deref(), Some("big"));
    let medium = app_state.drawn.treemap.iter().position(|&(tile, _)| name(&app_state, tile) == "medium.txt");
    app_state.treemap_choose(medium);
    app_state.treemap_enter();
    assert!(matches!(app_state.screen, crate::app::Screen::Panels), "a file is no directory to go into");
    assert_eq!(chosen(&app_state).as_deref(), Some("medium.txt"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// F1 draws the README logo between the keys and the high scores, centred, its
/// blocks in the directory colour and its shading in the border colour,
/// whatever the theme.
#[test]
fn f1_draws_the_logo_in_the_theme_colours() {
    let lines = help_lines(&Default::default());
    let scores = lines.iter().position(|(text, _)| text.trim() == "High scores").unwrap();
    let about = lines.iter().position(|(text, _)| text.trim() == "About").unwrap();
    let logo: Vec<usize> = lines.iter().enumerate().filter(|(_, (_, kind))| *kind == HelpLine::Logo).map(|(at, _)| at).collect();
    assert_eq!(logo.len(), 6);
    assert_eq!(logo[5] + 2, scores, "a blank row, then the high scores");
    assert!(scores < about, "About after the high scores");
    assert!(lines.last().unwrap().0.contains(env!("CARGO_PKG_REPOSITORY")), "About last");
    assert_eq!(lines[logo[0] - 1].0, "", "a blank row after the keys");
    assert!(lines[logo[0] - 2].0.contains("Type to search"), "after the last key");
    // Every heading has a blank row under it.
    for (at, (_, kind)) in lines.iter().enumerate() {
        if *kind == HelpLine::Heading {
            assert_eq!(lines[at + 1].0, "", "a blank row under {:?}", lines[at].0);
        }
    }

    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.dialog = Some(Dialog::Help);
    app_state.help_scroll = logo[0];
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(120, 40)).unwrap();
    render_ui(&mut terminal, &mut app_state);
    let buffer = terminal.backend().buffer();
    let at = |row: &str| {
        (0..40).find_map(|y| {
            let text: String = (0..120).map(|x| buffer[(x, y)].symbol().to_string()).collect();
            text.find(row).map(|byte| (text[..byte].chars().count() as u16, y))
        })
    };
    let (x, y) = at("███████╗███╗   ███╗ █████╗ ██╗  ██╗").expect("the logo's first row");
    assert_eq!(buffer[(x, y)].fg, crate::display::palette().directory, "a block");
    assert_eq!(buffer[(x + 7, y)].fg, crate::display::palette().border, "its shade");
    assert!(at("╚═╝     ╚═╝     ╚═╝ ╚════╝      ╚═╝").is_some_and(|(_, last)| last == y + 5), "six rows");
}

/// F1's keys are styled apart from their actions: before the dash on a main
/// line, and chords, F-keys, letters and key names among the words elsewhere.
#[test]
fn f1_tells_keys_from_what_they_do() {
    let keys = |text: &str| key_runs(text).into_iter().filter(|(_, key)| *key).map(|(run, _)| run).collect::<Vec<_>>();
    assert_eq!(keys("   F4 - Edit file (Ctrl+S/F2 save)"), ["F4", "Ctrl+S/F2"]);
    assert_eq!(keys("   Ctrl+Left/Right - Dir to that panel"), ["Ctrl+Left/Right"]);
    assert_eq!(keys("     F fit/fill, +/- zoom, W wrap"), ["F", "+/-", "W"]);
    assert_eq!(keys("     with a selection: all by [N] [E] [C]"), ["N", "E", "C"]);
    assert_eq!(keys("   Type to search, Esc to clear"), ["Esc"]);
    assert_eq!(keys("     Shift+F3 (or =) compare two files"), ["Shift+F3", "="]);
    // Hungarian starts an action with an article.
    assert_eq!(keys("   Alt+S - A két mappa szinkronizálása"), ["Alt+S"]);
    assert_eq!(keys("   F3 - View file (X text/hex/image)"), ["F3", "X"]);
    // Nothing lost or doubled along the way.
    let text = "     Alt+F5 (or Ctrl+Shift+F5) link, Tab hard";
    assert_eq!(key_runs(text).into_iter().map(|(run, _)| run).collect::<String>(), text);

    // Every main line under Keys contains a key, in every language; a line
    // below one may only continue its action.
    for language in crate::i18n::Language::ALL {
        crate::i18n::set_language(language);
        for (text, kind) in help_lines(&Default::default()) {
            if kind == HelpLine::Key && text.len() - text.trim_start().len() == 3 {
                assert!(!keys(&text).is_empty(), "{language:?}: no key in {text:?}");
            }
        }
    }
    crate::i18n::set_language(crate::i18n::Language::English);
}

/// A popup key row draws each key apart from its action: before the dash, or
/// without a dash, as far as its words look like keys.
#[test]
fn popup_hints_tell_keys_from_what_they_do() {
    let keys = |text: &str| key_hints(text).spans.into_iter().filter(|span| span.style == style_key()).map(|span| span.content.into_owned()).collect::<Vec<_>>();
    assert_eq!(keys("Y / Enter - Yes    N / Esc - No"), ["Y / Enter", "N / Esc"]);
    assert_eq!(keys("Type to narrow    Up/Down - Choose    Esc - Close"), ["Up/Down", "Esc"]);
    assert_eq!(keys("→ ← Copy  Del Delete  Space Leave  > < Mirror"), ["→ ←", "Del", "Space", "> <"]);
    // A multi-word description, and figures that are not keys.
    assert_eq!(keys("→ ← Kopiér  Del Slet  Space Lad være"), ["→ ←", "Del", "Space"]);
    assert_eq!(keys("3 of 10 entries    Esc - Cancel"), ["Esc"]);
    assert_eq!(keys("Comparing...    Esc - Stop and close"), ["Esc"]);
    // Nothing lost or doubled along the way.
    let text = "Tab - Field   ←/→ - Case   Enter - Rename   Esc - Cancel";
    assert_eq!(key_hints(text).spans.into_iter().map(|span| span.content.into_owned()).collect::<String>(), text);
}

/// The F-key bar and the editor's bottom bar style keys apart from actions,
/// leaving the file name and position unchanged.
#[test]
fn the_bottom_bars_tell_keys_from_what_they_do() {
    let dir = std::env::temp_dir().join(format!("fm84-bar-keys-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("notes.txt"), "hello").unwrap();
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    let (width, height) = (160, 30);
    let colour_of = |app_state: &mut AppState, text: &str| {
        let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
        render_ui(&mut terminal, app_state);
        let buffer = terminal.backend().buffer().clone();
        // The lowest row it is on, by its first character's cell.
        (0..height)
            .rev()
            .find_map(|y| {
                let row: Vec<&str> = (0..width).map(|x| buffer[(x, y)].symbol()).collect();
                let at = row.join("").find(text)?;
                let x = row.join("")[..at].chars().count() as u16;
                Some(buffer[(x, y)].fg)
            })
            .unwrap_or_else(|| panic!("{text} not drawn"))
    };
    let (key, said) = (style_key().fg, style_title().fg);
    assert_eq!(Some(colour_of(&mut app_state, "F5 ")), key);
    assert_eq!(Some(colour_of(&mut app_state, "Copy")), said);

    app_state.open_editor(dir.join("notes.txt")).unwrap();
    assert_eq!(Some(colour_of(&mut app_state, "Ctrl+F")), key);
    assert_eq!(Some(colour_of(&mut app_state, "Find")), said);
    assert_eq!(Some(colour_of(&mut app_state, "notes.txt")), said);
    assert_eq!(Some(colour_of(&mut app_state, "Ln 1")), said);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A row deleted for good bursts in place of its content, and its neighbours
/// are drawn as usual.
#[test]
fn a_row_deleted_for_good_bursts() {
    let dir = std::env::temp_dir().join(format!("fm84-burst-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("doomed.txt"), "x").unwrap();
    std::fs::write(dir.join("spared.txt"), "x").unwrap();
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.active_side = Side::Left;
    app_state.open_dir(Side::Left, dir.clone(), None);
    app_state.explode_then_delete(vec![(dir.join("doomed.txt"), false)]);
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(120, 30)).unwrap();
    render_ui(&mut terminal, &mut app_state);
    let buffer = terminal.backend().buffer();
    let screen: String = (0..30).map(|y| (0..120).map(|x| buffer[(x, y)].symbol().to_string()).collect::<String>() + "\n").collect();
    assert!(!screen.contains("doomed"), "{screen}");
    assert!(screen.contains("spared"), "{screen}");
    assert!(screen.contains('█'), "{screen}");
    app_state.explosion = None;
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The `colors` file in the panel: a file's first matching line wins, a light
/// theme takes a pair's second colour, a style alone keeps the hashed colour,
/// and directories or unmatched files are drawn as usual.
#[test]
fn files_are_drawn_in_the_colours_file_gives_them() {
    use ratatui::style::Color;
    let dir = std::env::temp_dir().join(format!("fm84-file-colours-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sub.rs")).unwrap();
    for name in ["main.rs", "pack.tar.gz", "notes.md", "plain.txt", "Makefile"] {
        std::fs::write(dir.join(name), "").unwrap();
    }
    crate::display::set_file_colors(crate::options::parse_colors("tar.gz = #ff0000\ngz rs = #00ff00 / #004400\nmakefile = #0000ff\nmd = bold\nrs = #ffffff\n"));

    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.open_dir(Side::Left, dir.clone(), None);
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(120, 30)).unwrap();
    let mut drawn = |app_state: &mut AppState, name: &str| {
        crate::display::apply(&app_state.options);
        render_ui(&mut terminal, app_state);
        let buffer = terminal.backend().buffer();
        let (x, y) = (0..30)
            .find_map(|y| {
                let text: String = (0..60).map(|x| buffer[(x, y)].symbol().to_string()).collect();
                text.find(name).map(|byte| (text[..byte].chars().count() as u16, y))
            })
            .unwrap_or_else(|| panic!("{name} drawn"));
        (buffer[(x, y)].fg, buffer[(x, y)].modifier)
    };
    assert_eq!(drawn(&mut app_state, "pack").0, Color::Rgb(255, 0, 0), "the first line for it");
    assert_eq!(drawn(&mut app_state, "main").0, Color::Rgb(0, 255, 0), "not the later one");
    assert_eq!(drawn(&mut app_state, "Makefile").0, Color::Rgb(0, 0, 255), "a whole name");
    let (color, modifier) = drawn(&mut app_state, "notes");
    assert_eq!(color, crate::utils::extension_color("md", false), "a style alone keeps the colour");
    assert!(modifier.contains(Modifier::BOLD));
    assert_eq!(drawn(&mut app_state, "plain").0, crate::utils::extension_color("txt", false), "no line for it");
    assert_eq!(drawn(&mut app_state, "sub").0, palette().directory, "a directory is a directory");

    // On a light background - asked of the lookup itself, since setting a light
    // theme for drawing would leak into the tests drawing alongside.
    let light = |name: &str, extension: &str| crate::display::file_style_on(name, extension, true).0;
    assert_eq!(light("main.rs", "rs"), Color::Rgb(0, 0x44, 0), "light takes the second");
    assert_eq!(light("pack.tar.gz", "gz"), Color::Rgb(255, 0, 0), "or the one there is");
    assert_eq!(light("plain.txt", "txt"), crate::utils::extension_color("txt", true), "and the hashed one its own");

    // Ctrl+B names each file by relative path: matching still uses the file's
    // own name.
    std::fs::create_dir_all(dir.join("deep")).unwrap();
    std::fs::write(dir.join("deep").join("GNUmakefile"), "").unwrap();
    crate::display::set_file_colors(crate::options::parse_colors("gnumakefile = #0000ff\n"));
    app_state.toggle_flat();
    let started = std::time::Instant::now();
    while app_state.panel_busy(Side::Left) {
        assert!(started.elapsed() < std::time::Duration::from_secs(10), "the flat listing never came");
        std::thread::sleep(std::time::Duration::from_millis(5));
        app_state.poll_listings();
    }
    assert_eq!(drawn(&mut app_state, "GNUmakefile").0, Color::Rgb(0, 0, 255), "a whole name, flat");

    crate::display::set_file_colors(Vec::new());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// F11's full-height column lines: off, the separator stops at the last entry;
/// on, it runs from the heading to the panel's bottom, and entry rows read as
/// before.
#[test]
fn column_lines_can_run_the_whole_height() {
    let dir = std::env::temp_dir().join(format!("fm84-full-height-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("one.txt"), "1").unwrap();

    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.open_dir(Side::Left, dir.clone(), None);
    app_state.open_dir(Side::Right, dir.clone(), None);
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(120, 30)).unwrap();
    let mut rows = |app_state: &mut AppState| {
        crate::display::apply(&app_state.options);
        render_ui(&mut terminal, app_state);
        let buffer = terminal.backend().buffer();
        (0..30).map(|y| (0..60).map(|x| buffer[(x, y)].symbol()).collect::<String>()).collect::<Vec<String>>()
    };
    let lines = |row: &String| row.matches('│').count();
    let off = rows(&mut app_state);
    let entry = off.iter().position(|row| row.contains("one ")).expect("the entry drawn");
    let heading = off.iter().position(|row| row.contains("Name")).expect("the heading drawn");
    assert!(lines(&off[entry]) > lines(&off[entry + 2]), "the lines stop at the last entry: {off:#?}");

    app_state.options.full_height_lines = true;
    let on = rows(&mut app_state);
    assert_eq!(on[entry], off[entry], "an entry as it was");
    assert!((heading + 1..entry).all(|y| on[y] == off[y]), "and those above it");
    let bottom = on.iter().rposition(|row| lines(row) == lines(&on[entry])).unwrap();
    assert!(bottom > entry + 10, "down to the bottom: {on:#?}");
    assert!((entry..=bottom).all(|y| lines(&on[y]) == lines(&on[entry])), "{on:#?}");
    assert_eq!(lines(&on[heading]), lines(&on[entry]), "through the heading: {on:#?}");

    std::fs::remove_dir_all(&dir).unwrap();
}

/// F11's directory brackets: on (the default), a directory reads [name]; off,
/// just its name - files unchanged either way.
#[test]
fn directory_brackets_can_be_turned_off() {
    let dir = std::env::temp_dir().join(format!("fm84-dir-brackets-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("inner")).unwrap();
    std::fs::write(dir.join("one.txt"), "1").unwrap();

    let mut app_state = AppState::new();
    app_state.options = Options::default();
    assert!(app_state.options.dir_brackets, "on to start with");
    app_state.open_dir(Side::Left, dir.clone(), None);
    app_state.open_dir(Side::Right, dir.clone(), None);
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(120, 30)).unwrap();
    let mut screen = |app_state: &mut AppState| {
        render_ui(&mut terminal, app_state);
        let buffer = terminal.backend().buffer();
        (0..30).map(|y| (0..120).map(|x| buffer[(x, y)].symbol()).collect::<String>()).collect::<Vec<String>>().join("\n")
    };
    let on = screen(&mut app_state);
    assert!(on.contains("[inner]") && on.contains("one "), "{on}");

    app_state.options.dir_brackets = false;
    let off = screen(&mut app_state);
    assert!(!off.contains("[inner]") && off.contains("inner") && off.contains("one "), "{off}");

    std::fs::remove_dir_all(&dir).unwrap();
}

/// F11's Turbo: neon turned up, scanlines on the panels, and F1's logo blinking -
/// none of it with Turbo off.
#[test]
fn turbo_turns_the_neon_up() {
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    crate::display::apply(&app_state.options);
    let plain = (palette().title, palette().background);
    app_state.options.turbo = true;
    crate::display::apply(&app_state.options);
    assert_ne!(palette().title, plain.0, "text turned up");
    assert_eq!(palette().background, plain.1, "what is behind it left alone");

    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
    render_ui(&mut terminal, &mut app_state);
    let buffer = terminal.backend().buffer().clone();
    // Inside the panels, every other row dimmed.
    let dimmed = |y: u16| (1..99).all(|x| buffer[(x, y)].modifier.contains(Modifier::DIM));
    let rows: Vec<bool> = (6..12).map(dimmed).collect();
    assert!(rows.windows(2).all(|pair| pair[0] != pair[1]), "{rows:?}");

    // F1's logo goes out and back by the clock: over a second of frames, some
    // have its blocks lit and some not.
    app_state.dialog = Some(Dialog::Help);
    app_state.help_scroll = help_lines(&app_state.scores).iter().position(|(_, kind)| *kind == HelpLine::Logo).unwrap();
    let mut seen = std::collections::HashSet::new();
    let started = std::time::Instant::now();
    while seen.len() < 2 && started.elapsed() < std::time::Duration::from_millis(1500) {
        render_ui(&mut terminal, &mut app_state);
        let buffer = terminal.backend().buffer().clone();
        let block = (0..30).flat_map(|y| (0..100).map(move |x| (x, y))).find(|&(x, y)| buffer[(x, y)].symbol() == "█").unwrap();
        seen.insert(buffer[block].modifier.contains(Modifier::BOLD));
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(seen.len(), 2, "the logo blinks");

    app_state.options.turbo = false;
    crate::display::apply(&app_state.options);
    assert_eq!(palette().title, plain.0);
}

/// F11's night drive: idle long enough on the panels, and only with the option
/// on, the screen shows the grid under the logo; the next input only wakes it,
/// and the panels return as they were.
#[test]
fn left_alone_fm84_drives_until_a_key() {
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    // Screens before and after are compared whole: with the clock on, a second
    // ticking over between them occasionally made them differ.
    app_state.options.clock = crate::options::Clock::Off;
    crate::display::apply(&app_state.options);
    let minutes = |count: u64| std::time::Instant::now().checked_sub(std::time::Duration::from_secs(count * 60)).unwrap();
    let long_ago = minutes(5);
    app_state.last_input = long_ago;
    app_state.poll_night_drive();
    assert!(app_state.night_drive.is_none(), "not with the option off");

    // As long as F11 says, and no sooner.
    app_state.options.night_drive_minutes = 5;
    app_state.last_input = minutes(4);
    app_state.poll_night_drive();
    assert!(app_state.night_drive.is_none(), "not before it has been long enough");

    app_state.last_input = long_ago;
    app_state.dialog = Some(Dialog::Help);
    app_state.poll_night_drive();
    assert!(app_state.night_drive.is_none(), "not over something open");
    app_state.dialog = None;

    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
    render_ui(&mut terminal, &mut app_state);
    let panels: String = terminal.backend().buffer().content().iter().map(|cell| cell.symbol()).collect();

    app_state.poll_night_drive();
    assert!(app_state.night_drive.is_some());
    render_ui(&mut terminal, &mut app_state);
    let screen: String = terminal.backend().buffer().content().iter().map(|cell| cell.symbol()).collect();
    assert!(screen.contains("╚═╝     ╚═╝     ╚═╝"), "the logo");
    assert!(!screen.contains("F10"), "the key bar gone with the panels");

    // Woken, and nothing else: the panels unchanged.
    assert!(app_state.wake(), "a key that only wakes");
    assert!(!app_state.wake(), "the next one goes through");
    render_ui(&mut terminal, &mut app_state);
    let back: String = terminal.backend().buffer().content().iter().map(|cell| cell.symbol()).collect();
    assert_eq!(back, panels);
}

/// A ghost hunt's rows are drawn faded, each with a ghost; a panel fed anything
/// else is not.
#[test]
fn ghosts_are_drawn_faded() {
    let dir = std::env::temp_dir().join(format!("fm84-ghost-rows-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("boo.txt"), "boo").unwrap();
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.options.icon_style = crate::options::IconStyle::Plain;
    app_state.open_dir(Side::Left, dir.clone(), None);
    let row = |app_state: &mut AppState, kind| {
        app_state.left.flat = Some(crate::app::Flat {
            dir: dir.clone(),
            feed: Some(std::sync::Arc::new(vec![(PathBuf::from("boo.txt"), false)])),
            kind,
        });
        app_state.reload_panel(Side::Left, None);
        let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
        render_ui(&mut terminal, app_state);
        let buffer = terminal.backend().buffer().clone();
        let (x, y) = (0..30).flat_map(|y| (0..50).map(move |x| (x, y))).find(|&(x, y)| buffer[(x, y)].symbol() == "b" && buffer[(x + 1, y)].symbol() == "o").expect("the row");
        let before: String = (0..x).map(|at| buffer[(at, y)].symbol()).collect();
        (before.contains('~'), buffer[(x, y)].modifier.contains(Modifier::DIM))
    };
    assert_eq!(row(&mut app_state, crate::app::FeedKind::Ghosts), (true, true));
    assert_eq!(row(&mut app_state, crate::app::FeedKind::Found), (false, false));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Alt+F10's tree: ncd-style lines between directories, in box lines or ASCII,
/// each marked for its state - drawn in place of the panel's files.
#[test]
fn the_tree_is_drawn_with_its_lines() {
    use crate::app::{TreeMark, TreeRow};
    let row = |last: Vec<bool>, mark| TreeRow { path: PathBuf::from("/x"), last, mark };
    assert_eq!(tree_prefix(&row(vec![], TreeMark::Open), false), "▾ ");
    assert_eq!(tree_prefix(&row(vec![false], TreeMark::Closed), false), "├─▸ ");
    assert_eq!(tree_prefix(&row(vec![false, true], TreeMark::Empty), false), "│  └── ");
    assert_eq!(tree_prefix(&row(vec![true, false], TreeMark::Reading), false), "   ├─… ");
    assert_eq!(tree_prefix(&row(vec![false, true], TreeMark::Unread), true), "|  `-+ ");

    let dir = std::env::temp_dir().join(format!("fm84-tree-draw-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("inner")).unwrap();
    std::fs::write(dir.join("listed-file.txt"), "x").unwrap();
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.active_side = Side::Left;
    app_state.open_dir(Side::Left, dir.clone(), None);
    app_state.toggle_tree();
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
    render_ui(&mut terminal, &mut app_state);
    let left: String = (0..30).flat_map(|y| (0..50).map(move |x| (x, y))).map(|(x, y)| terminal.backend().buffer()[(x, y)].symbol().to_string()).collect();
    assert!(left.contains("Directory tree"));
    assert!(left.contains("inner"));
    assert!(!left.contains("listed-file"), "the files are not drawn under it");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A click on a tree row moves the cursor there, one on its mark opens or
/// closes it, and a double click is Enter.
#[test]
fn the_tree_answers_the_mouse() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let dir = std::env::temp_dir().join(format!("fm84-tree-mouse-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("one/inner")).unwrap();
    std::fs::create_dir_all(dir.join("two")).unwrap();
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.active_side = Side::Left;
    app_state.open_dir(Side::Left, dir.clone(), None);
    app_state.toggle_tree();
    app_state.tree_expand();
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(100, 40)).unwrap();
    // Whole names only: other tests' temp directories are in the tree, and
    // "one" is in "fm84-phone-clipboard".
    let find = |terminal: &Terminal<ratatui::backend::TestBackend>, name: &str| {
        let buffer = terminal.backend().buffer();
        (0..40u16).find_map(|y| {
            let line: Vec<String> = (0..50u16).map(|x| buffer[(x, y)].symbol().to_string()).collect();
            let word = |at: usize| line.get(at).is_some_and(|cell| cell.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_'));
            let cells: Vec<char> = name.chars().collect();
            (0..line.len().saturating_sub(cells.len()))
                .find(|&at| cells.iter().enumerate().all(|(i, c)| line[at + i] == c.to_string()) && (at == 0 || !word(at - 1)) && !word(at + cells.len()))
                .map(|at| (at as u16, y))
        })
    };
    let click = |app_state: &mut AppState, (x, y): (u16, u16)| {
        let event = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: x,
            row: y,
            modifiers: crossterm::event::KeyModifiers::NONE,
        };
        crate::input::handle_mouse_for_tests(app_state, event);
    };
    render_ui(&mut terminal, &mut app_state);
    let (x, y) = find(&terminal, "one").expect("drawn");
    click(&mut app_state, (x, y));
    let tree = app_state.left.tree.as_ref().unwrap();
    assert_eq!(tree.rows[tree.cursor].path, dir.join("one"));
    // On its mark, two cells before the name: opened.
    click(&mut app_state, (x - 2, y));
    render_ui(&mut terminal, &mut app_state);
    assert!(find(&terminal, "inner").is_some(), "opened");
    // Twice on the name, a moment apart: Enter, the other panel sent there.
    let (x, y) = find(&terminal, "two").unwrap();
    click(&mut app_state, (x, y));
    click(&mut app_state, (x, y));
    assert_eq!(app_state.right.dir, dir.join("two"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// F11's corners: square by default, rounded on every box when asked - the
/// screen's frame, the panels and popups alike.
#[test]
fn corners_can_be_rounded_everywhere() {
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    assert_eq!(app_state.options.corners, crate::options::Corners::Square);
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
    let mut screen = |app_state: &mut AppState| {
        crate::display::apply(&app_state.options);
        render_ui(&mut terminal, app_state);
        let buffer = terminal.backend().buffer();
        (0..30).flat_map(|y| (0..100).map(move |x| (x, y))).map(|(x, y)| buffer[(x, y)].symbol().to_string()).collect::<String>()
    };
    app_state.dialog = Some(Dialog::Options { editing: None });
    let square = screen(&mut app_state);
    assert!(square.contains('┌') && square.contains('┘'));
    assert!(!square.contains('╭') && !square.contains('╯'));

    app_state.options.corners = crate::options::Corners::Rounded;
    let rounded = screen(&mut app_state);
    assert!(!rounded.contains('┌') && !rounded.contains('┐') && !rounded.contains('└') && !rounded.contains('┘'), "a square corner left");
    assert!(rounded.matches('╭').count() >= 2, "the frame and the popup");
    assert_eq!(rounded.matches('╭').count(), square.matches('┌').count());
    app_state.options = Options::default();
    crate::display::apply(&app_state.options);
}

/// F11's Outer frame off: no line along the screen's edges, while the text on
/// them, the inner lines and popup frames all stay.
#[test]
fn outer_frame_can_be_left_off() {
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    assert!(app_state.options.outer_frame);
    let (width, height) = (100u16, 30u16);
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
    let mut screen = |app_state: &mut AppState| {
        crate::display::apply(&app_state.options);
        render_ui(&mut terminal, app_state);
        let buffer = terminal.backend().buffer();
        (0..height).map(|y| (0..width).map(|x| buffer[(x, y)].symbol().to_string()).collect::<String>()).collect::<Vec<_>>()
    };
    let edges = |rows: &[String]| -> String {
        let column = |row: &String, x: usize| row.chars().nth(x).unwrap();
        let mut edges: String = rows[0].chars().chain(rows[rows.len() - 1].chars()).collect();
        edges.extend(rows.iter().flat_map(|row| [column(row, 0), column(row, width as usize - 1)]));
        edges
    };

    let framed = screen(&mut app_state);
    assert!(edges(&framed).contains('┌') && edges(&framed).contains('│'));

    app_state.options.outer_frame = false;
    let bare = screen(&mut app_state);
    let left_on_edges = edges(&bare);
    for line in ['┌', '┐', '└', '┘', '│', '├', '┤', '┬', '┴'] {
        assert!(!left_on_edges.contains(line), "{line} left on the edge");
    }
    // Along the top and bottom, no dashes: the text there stays.
    assert!(!bare[0].contains('─') && !bare[height as usize - 1].contains('─'));
    assert!(bare[0].contains(TITLE) && bare[height as usize - 1].contains("F1"));
    // Inner lines reach the side, the panel divider as before.
    assert!(bare[3].starts_with('─') && bare[3].ends_with('─') && bare[3].contains('┬'));
    assert_eq!(bare[10].chars().filter(|&c| c == '│').count(), framed[10].chars().filter(|&c| c == '│').count() - 2);

    // A popup keeps its frame.
    app_state.dialog = Some(Dialog::Options { editing: None });
    assert!(screen(&mut app_state).concat().contains('┌'));
    app_state.options = Options::default();
    crate::display::apply(&app_state.options);
}

/// F11's Animation: a directory's rows appearing in turn, the cursor sliding to
/// its row instead of jumping, popups wiping open, and a copy's new rows
/// glowing - none of it with the option off.
#[test]
fn animation_moves_the_panels_and_opens_the_popups() {
    use crate::app::{BOOT, FLASH, Flash, SLIDE, WIPE};
    let dir = std::env::temp_dir().join(format!("fm84-animation-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for n in 0..10 {
        std::fs::write(dir.join(format!("file{n:02}")), "x").unwrap();
    }
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    crate::display::apply(&app_state.options);
    app_state.open_dir(Side::Left, dir.clone(), None);
    app_state.open_dir(Side::Right, dir.clone(), None);
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
    // The left panel row holding a name, and whether it is drawn as the cursor.
    let mut draw = |app_state: &mut AppState| {
        render_ui(&mut terminal, app_state);
        terminal.backend().buffer().clone()
    };
    let row_of = |buffer: &ratatui::buffer::Buffer, name: &str| (0..30).find(|&y| (0..50).map(|x| buffer[(x, y)].symbol()).collect::<String>().contains(name));
    let cursor_on = |buffer: &ratatui::buffer::Buffer, y: u16| buffer[(10, y)].bg == palette().selected_background;
    let wait = |length: std::time::Duration| std::thread::sleep(length + std::time::Duration::from_millis(30));

    // Off: everything in place at once.
    let off = draw(&mut app_state);
    assert!(row_of(&off, "file09").is_some());
    assert!(!format!("{:?}", off.content()).contains('━'));

    app_state.options.animation = true;
    let booting = draw(&mut app_state);
    assert!(row_of(&booting, "file09").is_none(), "the last row not up yet");
    wait(BOOT);
    let up = draw(&mut app_state);
    let (first, last) = (row_of(&up, "file00").unwrap(), row_of(&up, "file09").unwrap());
    assert!(cursor_on(&up, first - 1), "the cursor on .. to begin with");

    // The cursor from .. to the last: sliding, then there.
    app_state.left.state.select(Some(10));
    let sliding = draw(&mut app_state);
    assert!(!cursor_on(&sliding, last), "not there at once");
    assert!((first - 1..last).any(|y| cursor_on(&sliding, y)), "somewhere on the way");
    wait(SLIDE);
    let there = draw(&mut app_state);
    assert!(cursor_on(&there, last) && !cursor_on(&there, first - 1));

    // A popup opens from its middle, a beam along its edges.
    app_state.dialog = Some(Dialog::Help);
    let opening = draw(&mut app_state);
    assert!(opening.content().iter().any(|cell| cell.symbol() == "━"), "a beam on the way open");
    wait(WIPE);
    let open = draw(&mut app_state);
    assert!(!open.content().iter().any(|cell| cell.symbol() == "━"), "open, the beam gone");
    app_state.dialog = None;

    // A copy's new rows glow briefly.
    app_state.flash = Some(Flash {
        paths: std::collections::HashSet::from([dir.join("file03")]),
        started: std::time::Instant::now(),
    });
    let glowing = draw(&mut app_state);
    let copied = row_of(&glowing, "file03").unwrap();
    assert_ne!(glowing[(20, copied)].bg, glowing[(20, copied + 1)].bg, "the copy's row lit");
    wait(FLASH);
    let faded = draw(&mut app_state);
    assert_eq!(faded[(20, copied)].bg, faded[(20, copied + 1)].bg, "and faded out");

    std::fs::remove_dir_all(&dir).unwrap();
}

/// F11's glow: the active panel's borders lit in the title colour and the other
/// panel's text dimmed - following Tab - and none of it with the option off,
/// the default.
#[test]
fn the_active_panel_glows_and_the_other_dims() {
    let dir = std::env::temp_dir().join(format!("fm84-glow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("alpha.txt"), "x").unwrap();
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    assert!(!app_state.options.focus_glow, "off to begin with");
    crate::display::apply(&app_state.options);
    app_state.open_dir(Side::Left, dir.clone(), None);
    app_state.open_dir(Side::Right, dir.clone(), None);
    app_state.active_side = Side::Left;
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(80, 16)).unwrap();
    let mut draw = |app_state: &mut AppState| {
        render_ui(&mut terminal, app_state);
        terminal.backend().buffer().clone()
    };
    // The left edge, the panel divider and the right edge on a middle row; and
    // where each panel's alpha.txt is.
    let (left_edge, middle, right_edge, row) = (0, 39, 79, 8);
    let alpha = |buffer: &ratatui::buffer::Buffer, from: u16| (from..from + 39).flat_map(|x| (4..12).map(move |y| (x, y))).find(|&(x, y)| buffer[(x, y)].symbol() == "a" && buffer[(x + 1, y)].symbol() == "l").unwrap();

    let off = draw(&mut app_state);
    assert_eq!(off[(left_edge, row)].fg, palette().border);
    let (left_alpha, right_alpha) = (alpha(&off, 1), alpha(&off, 41));
    assert_eq!(off[left_alpha].fg, off[right_alpha].fg, "both panels alike");

    app_state.options.focus_glow = true;
    let on = draw(&mut app_state);
    assert_eq!(on[(left_edge, row)].symbol(), "│", "the lines as they were, only lit");
    for x in [left_edge, middle] {
        assert_eq!(on[(x, row)].fg, palette().title, "the left panel's lines lit at {x}");
    }
    assert_eq!(on[(right_edge, row)].fg, palette().border, "not the other's own edge");
    assert_eq!(on[left_alpha].fg, off[left_alpha].fg, "the panel in use as it was");
    assert_ne!(on[right_alpha].fg, off[right_alpha].fg, "the other dimmed");

    app_state.active_side = Side::Right;
    let tabbed = draw(&mut app_state);
    assert_eq!(tabbed[(right_edge, row)].fg, palette().title);
    assert_eq!(tabbed[(left_edge, row)].fg, palette().border);
    assert_ne!(tabbed[left_alpha].fg, off[left_alpha].fg, "now the left one dimmed");

    std::fs::remove_dir_all(&dir).unwrap();
}

/// F11's minimap: beside viewer, editor or diff text longer than the view, two
/// columns of half blocks, the visible rows shaded, search matches and
/// differences lit; a click moves the view there. None for fitting text, and
/// none with the option off.
#[test]
fn the_minimap_draws_the_whole_text_beside_it() {
    use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
    let dir = std::env::temp_dir().join(format!("fm84-minimap-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let tall = dir.join("tall.txt");
    // A needle near the end, far from the first screen.
    std::fs::write(&tall, (0..200).map(|n| if n == 180 { "needle here\n".to_string() } else { format!("line {n}\n") }).collect::<String>()).unwrap();
    let short = dir.join("short.txt");
    std::fs::write(&short, "one\ntwo\n").unwrap();
    let other = dir.join("other.txt");
    std::fs::write(&other, (0..200).map(|n| if n == 100 { "changed\n".to_string() } else { format!("line {n}\n") }).collect::<String>()).unwrap();

    let (width, height) = (80u16, 24u16);
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    assert_eq!(app_state.options.minimap_width, 2, "two columns to begin with");
    crate::display::apply(&app_state.options);
    let mut draw = |app_state: &mut AppState| {
        render_ui(&mut terminal, app_state);
        terminal.backend().buffer().clone()
    };
    // The map's cells by colour: their top and bottom halves.
    let halves = |buffer: &ratatui::buffer::Buffer, map: &crate::minimap::Minimap| -> Vec<ratatui::style::Color> { (0..map.area.height).flat_map(|y| [buffer[(map.area.x, map.area.y + y)].fg, buffer[(map.area.x, map.area.y + y)].bg]).collect() };
    let click = |app_state: &mut AppState, column: u16, row: u16| {
        crate::input::handle_mouse_for_tests(
            app_state,
            MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column,
                row,
                modifiers: KeyModifiers::NONE,
            },
        );
        crate::input::handle_mouse_for_tests(
            app_state,
            MouseEvent {
                kind: MouseEventKind::Up(MouseButton::Left),
                column,
                row,
                modifiers: KeyModifiers::NONE,
            },
        );
    };

    for edit in [false, true] {
        let open = |app_state: &mut AppState, path: &PathBuf| {
            if edit {
                app_state.open_editor(path.clone()).unwrap();
            } else {
                app_state.open_viewer(path.clone()).unwrap();
            }
        };
        open(&mut app_state, &short);
        draw(&mut app_state);
        assert!(app_state.drawn.minimap.is_none(), "it all fits (edit: {edit})");

        open(&mut app_state, &tall);
        let buffer = draw(&mut app_state);
        let map = app_state.drawn.minimap.expect("a map for 200 lines");
        assert_eq!(map.area.width, 2);
        assert_eq!(map.area.right(), width - 1, "against the border");
        assert!((0..map.area.height).all(|y| buffer[(map.area.x, map.area.y + y)].symbol() == "▀"));
        let colours = halves(&buffer, &map);
        // The view's rows are shaded: the first halves differ from the last.
        assert_ne!(colours[0], colours[colours.len() - 6], "the view shaded (edit: {edit})");
        assert!(!colours.contains(&palette().title), "nothing lit yet");

        app_state.recall.find_term = "needle".to_string();
        app_state.find_shown = true;
        let buffer = draw(&mut app_state);
        let lit = halves(&buffer, &map).iter().position(|&colour| colour == palette().title).expect("the match lit");
        assert!(map.rows(lit).contains(&180), "where the match is: {lit}");
        app_state.find_shown = false;

        // A click at the map's bottom: the view goes to the end.
        click(&mut app_state, map.area.x, map.area.bottom() - 1);
        let offset = if edit { app_state.editor_mut().unwrap().scroll_offset } else { app_state.viewer_mut().unwrap().scroll_offset };
        assert!(offset > 150, "moved down to {offset} (edit: {edit})");
        click(&mut app_state, map.area.x, map.area.y);
        let offset = if edit { app_state.editor_mut().unwrap().scroll_offset } else { app_state.viewer_mut().unwrap().scroll_offset };
        assert_eq!(offset, 0, "and back to the top (edit: {edit})");
    }

    // Off: no map, and the text gets the room.
    app_state.options.minimap_width = 0;
    app_state.open_viewer(tall.clone()).unwrap();
    draw(&mut app_state);
    assert!(app_state.drawn.minimap.is_none());

    // Four wide, against the border likewise, every column drawn.
    app_state.options.minimap_width = 4;
    let buffer = draw(&mut app_state);
    let map = app_state.drawn.minimap.expect("a map four wide");
    assert_eq!((map.area.width, map.area.right()), (4, width - 1));
    assert!((map.area.left()..map.area.right()).all(|x| buffer[(x, map.area.y)].symbol() == "▀"));
    // Short lines: only the first of the four columns has text.
    let lit = |x: u16| buffer[(x, map.area.y + 3)].fg;
    assert_ne!(lit(map.area.x), lit(map.area.x + 3), "the text in the first column, not the last");
    app_state.options.minimap_width = 2;

    // The diff lights its differences.
    app_state.screen = Screen::Panels;
    app_state.compare_files(tall.clone(), other.clone());
    assert!(matches!(app_state.screen, Screen::Diff(_)));
    let buffer = draw(&mut app_state);
    let map = app_state.drawn.minimap.expect("a map beside the diff");
    let colours = halves(&buffer, &map);
    let lit: Vec<usize> = colours.iter().enumerate().filter(|&(_, &colour)| colour == palette().selected_marker).map(|(at, _)| at).collect();
    assert!(!lit.is_empty() && lit.iter().all(|&half| map.rows(half).any(|row| (99..=182).contains(&row))), "the differences: {lit:?}");

    std::fs::remove_dir_all(&dir).unwrap();
}

/// F11 on a screen too short for it: from the last option, Up moves the cursor
/// through the visible rows while the list stays, and the list moves only once
/// the cursor reaches its top.
#[test]
fn f11_scrolls_only_when_the_cursor_reaches_an_end() {
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    crate::display::apply(&app_state.options);
    app_state.dialog = Some(Dialog::Options { editing: None });
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
    let mut draw = |app_state: &mut AppState| {
        render_ui(&mut terminal, app_state);
        terminal.backend().buffer().clone()
    };
    let label_row = |buffer: &ratatui::buffer::Buffer, label: &str| (0..30).find(|&y| (0..100).map(|x| buffer[(x, y)].symbol()).collect::<String>().contains(label));
    // The row of the cursor's option, drawn as the cursor.
    let cursor_row = |buffer: &ratatui::buffer::Buffer, app_state: &AppState| {
        let y = label_row(buffer, OPTION_ROWS[app_state.options_cursor].label()).unwrap();
        assert!((0..100).any(|x| buffer[(x, y)].bg == palette().selected_background), "drawn as the cursor");
        y
    };

    let last = OPTION_ROWS.len() - 1;
    app_state.options_move_by(isize::MAX);
    let end = draw(&mut app_state);
    let bottom = cursor_row(&end, &app_state);
    let last_label = OPTION_ROWS[last].label();
    assert_eq!(label_row(&end, last_label), Some(bottom));

    app_state.options_move(false);
    let up = draw(&mut app_state);
    assert_eq!(cursor_row(&up, &app_state), bottom - 1, "the cursor moved up");
    assert_eq!(label_row(&up, last_label), Some(bottom), "the list stayed where it was");

    // Up to the top of what shows, then one more: only then does it move.
    let room = app_state.drawn.options_room;
    for _ in 0..room {
        app_state.options_move(false);
        draw(&mut app_state);
    }
    assert!(label_row(&draw(&mut app_state), last_label).is_none(), "scrolled once past the top");
    assert!(app_state.options_cursor < last - 1);
}

/// The glow dims the other panel whatever its file colours: a colour named or
/// numbered in the `colors` file, like `bright-red`, cannot be mixed with the
/// background as RGB can, and is dimmed anyway.
#[test]
fn the_glow_dims_files_in_named_colours_too() {
    let dir = std::env::temp_dir().join(format!("fm84-glow-named-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("alpha.txt"), "x").unwrap();
    std::fs::write(dir.join("beta.log"), "x").unwrap();
    crate::display::set_file_colors(crate::options::parse_colors("txt = bright-red\nlog = 208\n"));
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.options.focus_glow = true;
    crate::display::apply(&app_state.options);
    app_state.open_dir(Side::Left, dir.clone(), None);
    app_state.open_dir(Side::Right, dir.clone(), None);
    app_state.active_side = Side::Left;
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(80, 16)).unwrap();
    render_ui(&mut terminal, &mut app_state);
    let buffer = terminal.backend().buffer().clone();
    crate::display::set_file_colors(Vec::new());
    std::fs::remove_dir_all(&dir).unwrap();

    let find = |from: u16, first: &str, second: &str| {
        (from..from + 38)
            .flat_map(|x| (4..12).map(move |y| (x, y)))
            .find(|&(x, y)| buffer[(x, y)].symbol() == first && buffer[(x + 1, y)].symbol() == second)
            .unwrap()
    };
    for (first, second, colour) in [("a", "l", ratatui::style::Color::LightRed), ("b", "e", ratatui::style::Color::Indexed(208))] {
        let (active, other) = (find(1, first, second), find(41, first, second));
        assert_eq!(buffer[active].fg, colour, "drawn in its own colour where the panel is in use");
        assert!(buffer[other].fg != colour || buffer[other].modifier.contains(Modifier::DIM), "{colour:?} dimmed in the other panel");
    }
}

/// A key row too wide for its popup breaks between keys, never inside one, each
/// row within the popup; all keys present, in their colours.
#[test]
fn a_row_of_keys_breaks_between_keys() {
    let text = "A - Overwrite all    S - Skip all    B - Keep both all";
    let rows = wrap_line(key_hints(text), 34);
    let shown: Vec<String> = rows.iter().map(|row| row.spans.iter().map(|span| span.content.as_ref()).collect()).collect();
    assert_eq!(shown, ["A - Overwrite all    S - Skip all", "B - Keep both all"]);
    assert!(rows.iter().all(|row| row.width() <= 34));
    assert!(rows.iter().all(|row| row.spans.first().is_some_and(|span| span.style == style_key())), "each row starts with a key");
    assert_eq!(wrap_line(key_hints(text), 80).len(), 1, "one row where it fits");
    // A key and action wider than a row alone gets its own row.
    assert_eq!(wrap_line(key_hints("Esc - Close    Enter - Something far too long to fit"), 20).len(), 2);
}

/// On an 80-column terminal, a popup's keys reach its bottom whole, on as many
/// rows as needed: Alt+J's and the bookmarks', whose lists leave room, and
/// F11's - on the Theme row too, with an extra key.
#[test]
fn every_key_a_popup_has_shows_on_a_narrow_terminal() {
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    crate::display::apply(&app_state.options);
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(80, 30)).unwrap();
    let mut screen = |app_state: &mut AppState| {
        render_ui(&mut terminal, app_state);
        let buffer = terminal.backend().buffer();
        (0..30).map(|y| (0..80).map(|x| buffer[(x, y)].symbol()).collect::<String>()).collect::<Vec<_>>().join("\n")
    };
    let theme = OPTION_ROWS.iter().position(|&row| row == crate::options::OptionRow::Theme).unwrap();
    type Opens = Box<dyn Fn(&mut AppState)>;
    let cases: Vec<(&str, Opens, Vec<&str>)> = vec![
        ("Alt+J", Box::new(|a: &mut AppState| a.open_jumps()), vec!["Type to narrow", "Up/Down - Choose", "Enter - Go", "Esc - Close"]),
        ("bookmarks", Box::new(|a: &mut AppState| a.open_bookmarks()), vec!["Enter/1-9 - Go", "A/Ins - Add here", "D/Del - Remove", "Esc - Close"]),
        ("F11", Box::new(|a: &mut AppState| a.dialog = Some(Dialog::Options { editing: None })), vec!["↑↓ - Move", "Enter/←→ - Change", "Esc - Close"]),
        (
            "F11 on Theme",
            Box::new(move |a: &mut AppState| {
                a.dialog = Some(Dialog::Options { editing: None });
                a.options_move_by(theme as isize);
            }),
            vec!["E - Edit the file colours", "Esc - Close"],
        ),
    ];
    for (name, open, keys) in cases {
        app_state.dialog = None;
        open(&mut app_state);
        let shown = screen(&mut app_state);
        for key in keys {
            assert!(shown.contains(key), "{name}: {key} not shown\n{shown}");
        }
    }
}

/// F1 at 80 columns, in every language: its longest line, wider than the popup
/// there, wraps instead of being cut off - every word on screen, every row
/// inside the popup.
#[test]
fn f1_breaks_a_line_too_wide_for_it() {
    let mut cut = Vec::new();
    for language in crate::i18n::Language::ALL {
        crate::i18n::set_language(language);
        let mut app_state = AppState::new();
        app_state.options = Options::default();
        crate::display::apply(&app_state.options);
        app_state.dialog = Some(Dialog::Help);
        let lines = help_lines(&app_state.scores);
        let widest = lines
            .iter()
            .filter(|(_, kind)| *kind == HelpLine::Item || *kind == HelpLine::Key)
            .map(|(text, _)| text.trim().to_string())
            .max_by_key(|text| text.chars().count())
            .unwrap();
        // Tall enough for everything, wrapped or not.
        let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(80, 300)).unwrap();
        render_ui(&mut terminal, &mut app_state);
        let buffer = terminal.backend().buffer();
        let screen: String = (0..300).map(|y| (0..80).map(|x| buffer[(x, y)].symbol()).collect::<String>()).collect::<Vec<_>>().join("\n");
        if let Some(word) = widest.split_whitespace().find(|word| !screen.contains(word)) {
            cut.push(format!("{language:?}: {word} of {widest}"));
        }
    }
    crate::i18n::set_language(crate::i18n::Language::English);
    assert!(cut.is_empty(), "cut off: {cut:#?}");
}

/// F11's git gutter, on by default: in the editor and viewer, a gutter bar
/// beside each line changed or added against HEAD; Alt+] and Alt+[ (also
/// Alt+Down and Alt+Up) between changes; the cursor line's last author in the
/// status bar, or that it is uncommitted; an edit marked as it is made; and
/// nothing with the option off.
#[test]
fn the_git_gutter_marks_what_changed_against_head() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let dir = std::env::temp_dir().join(format!("fm84-git-gutter-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let run = |arguments: &[&str]| {
        std::process::Command::new("git")
            .arg("-C")
            .arg(&dir)
            .args(["-c", "user.name=Ann Author", "-c", "user.email=ann@localhost", "-c", "commit.gpgsign=false"])
            .args(arguments)
            .output()
            .is_ok_and(|output| output.status.success())
    };
    if !run(&["init", "--quiet"]) {
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    let file = dir.join("file.txt");
    std::fs::write(&file, "one\ntwo\nthree\nfour\n").unwrap();
    assert!(run(&["add", "."]) && run(&["commit", "--quiet", "-m", "The first lines"]));
    std::fs::write(&file, "one\nTWO\nthree\nfour\nadded\n").unwrap();

    let mut app_state = AppState::new();
    app_state.options = Options::default();
    assert!(app_state.options.git_gutter, "on to begin with");
    crate::display::apply(&app_state.options);
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(100, 24)).unwrap();
    // HEAD's version arrives on a thread: redrawn until the marks appear.
    let mut settle = |app_state: &mut AppState| {
        let started = std::time::Instant::now();
        loop {
            app_state.poll_git_gutter();
            render_ui(&mut terminal, app_state);
            if app_state.git_marks().is_some() || started.elapsed() > std::time::Duration::from_secs(10) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        terminal.backend().buffer().clone()
    };
    // The gutter's last column on each line number's row, by line.
    let marks_shown = |buffer: &ratatui::buffer::Buffer| -> Vec<(String, String)> {
        // The number's cell, inside the frame and before the text: the mark is
        // in the next cell.
        let cell_of = |number: &str| (2..24).flat_map(|y| (1..7).map(move |x| (x, y))).find(|&(x, y)| buffer[(x, y)].symbol() == number);
        (1..=5)
            .map(|line| {
                let (x, y) = cell_of(&line.to_string()).unwrap();
                (buffer[(x + 1, y)].symbol().to_string(), format!("{:?}", buffer[(x + 1, y)].fg))
            })
            .collect()
    };
    let screen = |buffer: &ratatui::buffer::Buffer| (0..24).map(|y| (0..100).map(|x| buffer[(x, y)].symbol()).collect::<String>()).collect::<Vec<_>>().join("\n");
    let key = |app_state: &mut AppState, code: KeyCode, modifiers: KeyModifiers| {
        crate::input::handle_key_for_tests(app_state, KeyEvent::new(code, modifiers));
    };

    app_state.open_editor(file.clone()).unwrap();
    let editor = settle(&mut app_state);
    let shown = marks_shown(&editor);
    let (changed, added) = (format!("{:?}", palette().title), format!("{:?}", palette().directory));
    let outcome = (
        shown.clone(),
        screen(&editor),
        {
            // From the first line on to the change, the addition, and back.
            key(&mut app_state, KeyCode::Char(']'), KeyModifiers::ALT);
            let first = app_state.editor_mut().unwrap().cursor_line;
            key(&mut app_state, KeyCode::Down, KeyModifiers::ALT);
            let second = app_state.editor_mut().unwrap().cursor_line;
            key(&mut app_state, KeyCode::Char('['), KeyModifiers::ALT);
            let back = app_state.editor_mut().unwrap().cursor_line;
            (first, second, back)
        },
        {
            app_state.poll_git_gutter();
            let on_change = screen(&settle(&mut app_state));
            app_state.editor_mut().unwrap().cursor_line = 2;
            let on_kept = screen(&settle(&mut app_state));
            (on_change, on_kept)
        },
        {
            // An edit to the first line: marked as soon as made.
            app_state.editor_mut().unwrap().cursor_line = 0;
            app_state.editor_mut().unwrap().cursor_col = 0;
            app_state.editor_insert_char('X');
            marks_shown(&settle(&mut app_state))[0].0.clone()
        },
    );
    app_state.close_editor();
    app_state.open_viewer(file.clone()).unwrap();
    let viewer = marks_shown(&settle(&mut app_state));
    app_state.options.git_gutter = false;
    app_state.poll_git_gutter();
    let off = app_state.git_marks().is_none();
    std::fs::remove_dir_all(&dir).unwrap();

    let (shown, editor_screen, (first, second, back), (on_change, on_kept), edited) = outcome;
    assert_eq!(shown[0].0, " ", "line 1 as HEAD has it: {editor_screen}");
    assert_eq!(shown[1], ("▎".to_string(), changed.clone()), "line 2 changed");
    assert_eq!(shown[2].0, " ");
    assert_eq!(shown[4], ("▎".to_string(), added), "line 5 added");
    assert_eq!((first, second, back), (1, 4, 1), "from change to change");
    assert!(on_change.contains("Not committed yet"), "{on_change}");
    assert!(on_kept.contains("Ann Author") && on_kept.contains("The first lines"), "{on_kept}");
    assert_eq!(edited, "▎", "an edit marked as made");
    assert_eq!(viewer[1], ("▎".to_string(), changed), "the viewer marks it too");
    assert!(off, "nothing with the option off");
}

/// Alt+Q's popup: the QR code drawn module by module as the address encodes,
/// black on white with its margin, in half blocks - on an 80x24 terminal too -
/// with the address and status below; the download reported done; Esc stopping
/// the server. A terminal too small for the code shows the address to type.
#[test]
fn the_share_popup_draws_the_code_of_its_address() {
    use std::io::{Read, Write};
    let path = std::env::temp_dir().join(format!("fm84-share-popup-{}.txt", std::process::id()));
    std::fs::write(&path, "for the phone").unwrap();
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    crate::display::apply(&app_state.options);
    // Listening everywhere, as a share does, with two addresses to show.
    let serving = crate::share::serve(crate::share::What::File(path.clone()), "notes.txt".to_string(), std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED)).unwrap();
    let (first, second) = (std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), std::net::IpAddr::V4(std::net::Ipv4Addr::new(192, 168, 0, 35)));
    let view = crate::app::ShareView::new(serving, vec![first, second]).unwrap();
    let url = view.url();
    let code = view.code.clone();
    app_state.dialog = Some(Dialog::Share(Box::new(view)));

    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
    render_ui(&mut terminal, &mut app_state);
    let buffer = terminal.backend().buffer().clone();
    let text: String = (0..24).map(|y| (0..80).map(|x| buffer[(x, y)].symbol()).collect::<String>()).collect::<Vec<_>>().join("\n");
    // The code's top left: the first black-on-white cell, white above it.
    let black = ratatui::style::Color::Rgb(0, 0, 0);
    let side = code.0 + 4;
    let (x0, y0) = (0..24u16)
        .flat_map(|y| (0..80u16).map(move |x| (x, y)))
        .find(|&(x, y)| buffer[(x, y)].symbol() == "▀" && buffer[(x, y)].bg == ratatui::style::Color::Rgb(255, 255, 255) && buffer[(x, y)].fg != black)
        .unwrap_or_else(|| panic!("the code drawn\n{text}"));
    let shown = |row: usize, column: usize| {
        let cell = &buffer[(x0 + column as u16, y0 + (row / 2) as u16)];
        if row.is_multiple_of(2) { cell.fg == black } else { cell.bg == black }
    };
    let wanted = |row: usize, column: usize| {
        let (row, column) = (row.wrapping_sub(2), column.wrapping_sub(2));
        row < code.0 && column < code.0 && code.1[row * code.0 + column]
    };
    let mismatched = (0..side)
        .flat_map(|row| (0..side).map(move |column| (row, column)))
        .filter(|&(row, column)| row < side && shown(row, column) != wanted(row, column))
        .count();
    assert_eq!(mismatched, 0, "every module as the code has it\n{text}");
    // A blank row between the title and the code.
    let title_row = (0..24u16).find(|&y| (0..80u16).map(|x| buffer[(x, y)].symbol()).collect::<String>().contains("Share over the network")).unwrap();
    assert_eq!(y0, title_row + 2, "one row between the title and the code\n{text}");
    assert!((x0..x0 + side as u16).all(|x| buffer[(x, title_row + 1)].symbol() == " "), "and it empty\n{text}");
    assert!(text.contains(&format!("{url}  1/2")), "the address under it, the first of two\n{text}");
    assert!(text.contains("Waiting for the download"), "{text}");
    assert!(text.contains("Esc - Stop sharing") && text.contains("Tab - Another address"), "{text}");

    // Tab: the other address and its code; Shift+Tab back.
    let key = |app_state: &mut AppState, code: crossterm::event::KeyCode| {
        crate::input::handle_key_for_tests(app_state, crossterm::event::KeyEvent::new(code, crossterm::event::KeyModifiers::NONE));
    };
    key(&mut app_state, crossterm::event::KeyCode::Tab);
    let Some(Dialog::Share(view)) = &app_state.dialog else { panic!("still open") };
    assert!(view.url().starts_with("http://192.168.0.35:"));
    assert_ne!(view.code, code, "the code of the other address");
    render_ui(&mut terminal, &mut app_state);
    let other: String = terminal.backend().buffer().content().iter().map(|cell| cell.symbol()).collect();
    assert!(other.contains("192.168.0.35") && other.contains("2/2"), "{other}");
    key(&mut app_state, crossterm::event::KeyCode::BackTab);
    let Some(Dialog::Share(view)) = &app_state.dialog else { panic!("still open") };
    assert_eq!(view.url(), url, "and back");

    // The phone downloads it: reported done.
    let rest = url.strip_prefix("http://").unwrap();
    let (host, token) = rest.split_at(rest.find('/').unwrap());
    let mut stream = std::net::TcpStream::connect(host).unwrap();
    stream.write_all(format!("GET {token} HTTP/1.1\r\n\r\n").as_bytes()).unwrap();
    let mut got = Vec::new();
    stream.read_to_end(&mut got).unwrap();
    // Read to the end and closed, as a browser does.
    drop(stream);
    assert!(got.ends_with(b"for the phone"));
    let started = std::time::Instant::now();
    while !matches!(&app_state.dialog, Some(Dialog::Share(view)) if matches!(view.status, crate::app::ShareStatus::Done(_))) && started.elapsed() < std::time::Duration::from_secs(5) {
        app_state.poll_share();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    render_ui(&mut terminal, &mut app_state);
    let done: String = terminal.backend().buffer().content().iter().map(|cell| cell.symbol()).collect();
    assert!(done.contains("Sent to 127.0.0.1") && done.contains("Esc - Stop sharing"), "sent, and still shared until Esc\n{done}");

    // Too small for the code: the address alone.
    let mut small = Terminal::new(ratatui::backend::TestBackend::new(70, 16)).unwrap();
    render_ui(&mut small, &mut app_state);
    let shown_small: String = (0..16).map(|y| (0..70).map(|x| small.backend().buffer()[(x, y)].symbol()).collect::<String>()).collect::<Vec<_>>().join("\n");
    assert!(shown_small.contains("Too small for the code") && shown_small.contains(&url), "{shown_small}");

    // Esc: the popup closes, and the server stops.
    crate::input::handle_key_for_tests(&mut app_state, crossterm::event::KeyEvent::new(crossterm::event::KeyCode::Esc, crossterm::event::KeyModifiers::NONE));
    assert!(app_state.dialog.is_none());
    std::fs::remove_file(&path).unwrap();
}

/// Alt+Shift+Q's popup: the address's code, its purpose and the directory,
/// waiting for files; a file uploaded as the page does is counted, and lands in
/// the directory; after closing, Ctrl+Z undoes it.
#[test]
fn the_receive_popup_takes_a_file_and_ctrl_z_takes_it_back() {
    use std::io::{Read, Write};
    let base = std::env::temp_dir().join(format!("fm84-receive-popup-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let dir = base.join("inbox");
    std::fs::create_dir_all(&dir).unwrap();
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    crate::display::apply(&app_state.options);
    app_state.open_dir(Side::Left, dir.clone(), None);
    let receiving = crate::receive::receive(dir.clone(), std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)).unwrap();
    let view = crate::app::ReceiveView::new(receiving, vec![std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)]).unwrap();
    let url = view.url();
    app_state.dialog = Some(Dialog::Receive(Box::new(view)));

    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
    let mut screen = |app_state: &mut AppState| {
        render_ui(&mut terminal, app_state);
        terminal.backend().buffer().content().iter().map(|cell| cell.symbol()).collect::<String>()
    };
    let waiting = screen(&mut app_state);
    let name = dir.file_name().unwrap().to_string_lossy().into_owned();
    assert!(waiting.contains("Receive from a phone") && waiting.contains(&format!("into {name}")), "{waiting}");
    assert!(waiting.contains(&url) && waiting.contains("Waiting for files") && waiting.contains("Esc - Stop receiving"), "{waiting}");
    assert!(waiting.matches('▀').count() > 300, "the code drawn");

    // Uploaded as the page does.
    let rest = url.strip_prefix("http://").unwrap();
    let (host, token) = rest.split_at(rest.find('/').unwrap());
    let mut stream = std::net::TcpStream::connect(host).unwrap();
    stream.write_all(format!("PUT {token}/photo.jpg HTTP/1.1\r\nContent-Length: 5\r\n\r\nhello").as_bytes()).unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).unwrap();
    assert!(reply.starts_with("HTTP/1.1 201"), "{reply}");
    let started = std::time::Instant::now();
    while !matches!(&app_state.dialog, Some(Dialog::Receive(view)) if view.received == 1) && started.elapsed() < std::time::Duration::from_secs(5) {
        app_state.poll_receive();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let received = screen(&mut app_state);
    assert!(received.contains("Files received: 1 (5 B)"), "{received}");
    assert_eq!(std::fs::read(dir.join("photo.jpg")).unwrap(), b"hello");

    // Closed, then Ctrl+Z: gone, like an undone copy.
    crate::input::handle_key_for_tests(&mut app_state, crossterm::event::KeyEvent::new(crossterm::event::KeyCode::Esc, crossterm::event::KeyModifiers::NONE));
    assert!(app_state.dialog.is_none());
    app_state.undo_last();
    let started = std::time::Instant::now();
    while app_state.workers.job.is_some() && started.elapsed() < std::time::Duration::from_secs(5) {
        std::thread::sleep(std::time::Duration::from_millis(5));
        app_state.poll_transfer();
    }
    let gone = !dir.join("photo.jpg").exists();
    std::fs::remove_dir_all(&base).unwrap();
    assert!(gone, "taken back by Ctrl+Z");
}

/// Alt+W's "Remote" beside the clock: drawn where the mouse expects it, with
/// the clock and frame on or off, and a click on it shows the remote's code
/// like Alt+W - a click on the clock beside it does not.
#[test]
fn a_click_on_the_remote_mark_shows_its_code() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    let localhost = std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);
    let remote = crate::remote::serve(localhost).unwrap();
    let code = crate::share::qr(&remote.url(localhost)).unwrap();
    app_state.remote = Some(Box::new(crate::app::RemoteView {
        remote,
        addresses: vec![localhost],
        chosen: 0,
        code,
        phone: Some(localhost),
        failed: None,
    }));
    let click = |app_state: &mut AppState, (x, y): (u16, u16)| {
        let event = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: x,
            row: y,
            modifiers: crossterm::event::KeyModifiers::NONE,
        };
        crate::input::handle_mouse_for_tests(app_state, event);
    };
    for (clock, outer_frame) in [(crate::options::Clock::Hours24, true), (crate::options::Clock::Off, true), (crate::options::Clock::Hours12, false)] {
        app_state.options.clock = clock;
        app_state.options.outer_frame = outer_frame;
        app_state.dialog = None;
        let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
        crate::display::apply(&app_state.options);
        render_ui(&mut terminal, &mut app_state);
        let hit = app_state.drawn.remote_hit.expect("the mark was not placed");
        let buffer = terminal.backend().buffer();
        let drawn: String = (hit.x..hit.right()).map(|x| buffer[(x, hit.y)].symbol().to_string()).collect();
        assert_eq!(drawn, format!(" {} ", tc!("phone", "Remote")), "{clock:?}");

        if clock != crate::options::Clock::Off {
            click(&mut app_state, (hit.right() + 2, hit.y));
            assert!(app_state.dialog.is_none(), "the clock is not the mark");
        }
        click(&mut app_state, (hit.x + hit.width / 2, hit.y));
        assert!(matches!(app_state.dialog, Some(Dialog::Remote)), "{clock:?}");
    }
    // Stopped, there is no mark to click.
    app_state.stop_remote();
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
    render_ui(&mut terminal, &mut app_state);
    assert_eq!(app_state.drawn.remote_hit, None);
    app_state.options = Options::default();
    crate::display::apply(&app_state.options);
}

/// F11's drive light: a dot beside the clock in the border colour while idle,
/// and absent with the option off, the default.
#[test]
fn the_drive_light_sits_beside_the_clock() {
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    crate::display::apply(&app_state.options);
    let top = |app_state: &mut AppState| {
        let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
        render_ui(&mut terminal, app_state);
        let buffer = terminal.backend().buffer().clone();
        let line: String = (0..100u16).map(|x| buffer[(x, 0)].symbol().to_string()).collect();
        (line, buffer)
    };
    let (line, _) = top(&mut app_state);
    assert!(!line.contains('●'), "off by default: {line}");

    app_state.options.drive_led = true;
    let (line, buffer) = top(&mut app_state);
    let clock = line.find(app_state.drawn.cached_clock.as_str()).expect("the clock");
    let led = line.find('●').expect("the light");
    assert_eq!(line[led..clock].chars().count(), 2, "just before the clock: {line}");
    let x = line[..led].chars().count() as u16;
    assert_eq!(buffer[(x, 0)].fg, crate::display::palette().border, "dark with nothing running");
    assert_eq!(super::panels::drive_led_span(crate::app::DriveLed::Waiting).style.fg, Some(crate::display::drive_led_colors().1));
}

/// Alt+L's dialog: what is locked, the destination, and the password as dots -
/// never as typed. Unlocking has no Again.
#[test]
fn the_lock_dialog_hides_the_password() {
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    crate::display::apply(&app_state.options);
    let mut password = crate::app::TextInput::new();
    password.set("hunter2".to_string());
    let form = |unlock: bool, password: &crate::app::TextInput| crate::app::LockForm {
        sources: vec![(std::path::PathBuf::from("/tmp/notes.txt"), false), (std::path::PathBuf::from("/tmp/photos"), true)],
        unlock,
        input: {
            let mut input = crate::app::TextInput::new();
            input.set("/media/stick".to_string());
            input
        },
        default: std::path::PathBuf::from("/media/stick"),
        opened_with: "/media/stick".to_string(),
        focus: crate::app::LOCK_PASSWORD_ROW,
        password: password.clone(),
        again: password.clone(),
        wrong: false,
    };
    let screen = |app_state: &mut AppState| {
        let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(120, 40)).unwrap();
        render_ui(&mut terminal, app_state);
        let buffer = terminal.backend().buffer().clone();
        (0..40u16).map(|y| (0..120u16).map(|x| buffer[(x, y)].symbol().to_string()).collect::<String>()).collect::<Vec<_>>().join("\n")
    };
    app_state.dialog = Some(Dialog::Lock(Box::new(form(false, &password))));
    let shown = screen(&mut app_state);
    assert!(shown.contains("Lock with a password"));
    assert!(shown.contains("notes.txt, photos/"));
    assert!(shown.contains("/media/stick"));
    assert!(shown.contains("Again:"));
    assert!(!shown.contains("hunter2"), "the password shown as typed");

    app_state.dialog = Some(Dialog::Lock(Box::new(form(true, &password))));
    let shown = screen(&mut app_state);
    assert!(shown.contains("Unlock with its password"));
    assert!(!shown.contains("Again:"));
    assert!(!shown.contains("hunter2"));
    assert!(!shown.contains("Wrong password"));

    // Reopened after a wrong password, it says so.
    app_state.dialog = Some(Dialog::Lock(Box::new(crate::app::LockForm { wrong: true, ..form(true, &password) })));
    assert!(screen(&mut app_state).contains("Wrong password"));
}

/// The command palette: the field, the commands as F1 words them with keys in
/// F1's key colour, and the chosen one lit.
#[test]
fn the_palette_shows_commands_with_their_keys() {
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    crate::display::apply(&app_state.options);
    app_state.open_palette();
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(120, 40)).unwrap();
    render_ui(&mut terminal, &mut app_state);
    let buffer = terminal.backend().buffer().clone();
    let rows: Vec<String> = (0..40u16).map(|y| (0..120u16).map(|x| buffer[(x, y)].symbol().to_string()).collect()).collect();
    assert!(rows.iter().any(|row| row.contains("Command palette")));
    let (y, row) = rows.iter().enumerate().find(|(_, row)| row.contains("F1 - This help")).expect("the first command");
    let x = row.find("F1 - This help").unwrap();
    let x = row[..x].chars().count() as u16;
    assert_eq!(buffer[(x, y as u16)].fg, super::style_key().fg.unwrap(), "the key in F1's colour");
    assert_eq!(buffer[(x, y as u16)].bg, crate::display::palette().selected_background, "the first chosen");
}

/// The POST screen covers the panels: the BIOS name top left, the logo top
/// right, and how to skip at the bottom.
#[test]
fn the_post_screen_covers_the_panels() {
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    crate::display::apply(&app_state.options);
    app_state.start_post();
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(120, 40)).unwrap();
    render_ui(&mut terminal, &mut app_state);
    let buffer = terminal.backend().buffer().clone();
    let rows: Vec<String> = (0..40u16).map(|y| (0..120u16).map(|x| buffer[(x, y)].symbol().to_string()).collect()).collect();
    assert!(rows[1].trim_start().starts_with("FM84 BIOS v"), "{:?}", rows[1]);
    assert!(rows[1].trim_end().ends_with(super::help::LOGO[0]), "the logo at the right");
    assert!(rows[38].contains("Press DEL to enter SETUP"));
    assert!(!rows.iter().any(|row| row.contains("F10 Quit")), "no panels under it");
    app_state.post = None;
    render_ui(&mut terminal, &mut app_state);
    let bottom: String = (0..120u16).map(|x| terminal.backend().buffer()[(x, 39)].symbol().to_string()).collect();
    assert!(bottom.contains("F10 Quit"), "the panels back");
}

/// The hex editor draws as hexdump -C writes a row, sixteen bytes where they
/// fit and fewer where not.
#[test]
fn the_hex_editor_draws_rows_as_hexdump_does() {
    let path = std::env::temp_dir().join(format!("fm84-hex-draw-{}.bin", std::process::id()));
    let mut bytes = b"\x00ABCDEFGHIJKLMNO".to_vec();
    bytes.extend_from_slice(b"\x7fpq");
    std::fs::write(&path, &bytes).unwrap();
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.open_editor(path.clone()).unwrap();
    let rows = |width: u16, app_state: &mut AppState| {
        let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(width, 20)).unwrap();
        render_ui(&mut terminal, app_state);
        let area = app_state.drawn.editor_content_area;
        (0..2)
            .map(|y| (area.x..area.right()).map(|x| terminal.backend().buffer()[(x, area.y + y)].symbol().to_string()).collect::<String>().trim_end().to_string())
            .collect::<Vec<_>>()
    };

    let wide = rows(100, &mut app_state);
    assert_eq!(wide[0], "00000000  00 41 42 43 44 45 46 47  48 49 4a 4b 4c 4d 4e 4f  |.ABCDEFGHIJKLMNO|");
    assert_eq!(wide[1], "00000010  7f 70 71                                          |.pq|");
    assert_eq!(app_state.drawn.hex_per_line, 16);
    let narrow = rows(50, &mut app_state);
    assert_eq!(narrow[0], "00000000  00 41 42 43  44 45 46 47  |.ABCDEFG|");
    assert_eq!(app_state.drawn.hex_per_line, 8);

    std::fs::remove_file(path).unwrap();
}

/// F3 on a sound draws its waveform: silence as a line through the middle,
/// sound as blocks above and below it, and the time along the bottom. The
/// status bar says what it is, and X goes on to its bytes.
#[test]
fn a_sound_is_viewed_as_its_waveform() {
    let path = std::env::temp_dir().join(format!("fm84-wave-{}.wav", std::process::id()));
    // Two seconds at 8 kHz: silent, then at full scale.
    let samples: Vec<i16> = (0..16_000)
        .map(|index| {
            if index < 8000 {
                0
            } else if index % 2 == 0 {
                32767
            } else {
                -32768
            }
        })
        .collect();
    std::fs::write(&path, crate::viewer::tests_wav_of(&samples, 1, 8000)).unwrap();
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.open_viewer(path.clone()).unwrap();
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(60, 20)).unwrap();
    // Decoded on its own thread: "Reading" until it comes.
    let started = std::time::Instant::now();
    while app_state.viewer().unwrap().audio_loading.is_some() {
        assert!(started.elapsed() < std::time::Duration::from_secs(10), "never decoded");
        app_state.poll_audio();
    }
    assert_eq!(app_state.viewer().unwrap().syntax_name, "WAV 8 kHz, mono, 0:02");
    render_ui(&mut terminal, &mut app_state);
    let area = app_state.drawn.viewer_content_area;
    let cell = |x: u16, y: u16| terminal.backend().buffer()[(area.x + x, area.y + y)].symbol().to_string();
    let middle = (area.height - 1) / 2;
    assert_eq!(cell(2, middle), "─", "silent at first");
    assert_eq!(cell(area.width - 3, middle), "█", "loud later");
    assert_eq!(cell(area.width - 3, 0), "█", "at full scale, to the top");
    assert_eq!(cell(2, 0), " ");
    let bottom: String = (0..area.width).map(|x| cell(x, area.height - 1)).collect();
    assert!(bottom.starts_with("┆0.0s") && bottom.ends_with("2.0s┆"), "{bottom}");

    app_state.viewer_next_mode();
    assert_eq!(app_state.viewer().unwrap().mode, ViewMode::Text);
    app_state.viewer_next_mode();
    app_state.viewer_next_mode();
    assert_eq!(app_state.viewer().unwrap().mode, ViewMode::Audio);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn the_timeline_marks_minutes_past_one() {
    let line = super::screens::timeline_for_test(50, 185.0);
    assert!(line.starts_with("┆0:00") && line.contains("┆0:59") && line.ends_with("3:05┆"), "{line}");
    assert_eq!(line.chars().count(), 50);
}

/// Alt+F12's brief view: the names in columns down then across, the cursor's
/// column kept in view; Left and Right go a column across, and a click lands
/// on the entry under it, in any column.
#[test]
fn the_brief_view_lays_names_out_in_columns() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let dir = std::env::temp_dir().join(format!("fm84-brief-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for at in 0..150 {
        std::fs::write(dir.join(format!("file{at:03}.txt")), "").unwrap();
    }
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.options.icon_style = IconStyle::Plain;
    app_state.active_side = Side::Left;
    app_state.open_dir(Side::Left, dir.clone(), None);
    app_state.open_dir(Side::Right, dir.clone(), None);
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(120, 30)).unwrap();
    let mut draw = |app_state: &mut AppState| {
        render_ui(&mut terminal, app_state);
        let buffer = terminal.backend().buffer().clone();
        (0..30).map(|y| (0..60).map(|x| buffer[(x, y)].symbol()).collect::<String>()).collect::<Vec<String>>()
    };
    let key = |app_state: &mut AppState, code: KeyCode, modifiers: KeyModifiers| crate::input::handle_key_for_tests(app_state, KeyEvent::new(code, modifiers));

    key(&mut app_state, KeyCode::F(12), KeyModifiers::ALT);
    assert_eq!(app_state.options.brief, [true, false]);
    draw(&mut app_state);
    let grid = app_state.drawn.brief[0].expect("the left panel is brief");
    assert!(app_state.drawn.brief[1].is_none());
    assert_eq!(grid.columns, 3, "{grid:?}");
    let screen = draw(&mut app_state);
    // ".." then the files, down the first column and on into the second, on
    // one row with lines between.
    let first = screen.iter().find(|row| row.contains("..")).unwrap_or_else(|| panic!("the first row drawn: {screen:#?}"));
    assert!(first.matches('│').count() >= 3, "{first}");
    let next = format!("file{:03}.txt", grid.rows - 1);
    assert!(first.contains(&next), "{first} holds {next}");

    // Right goes a column across, Left back.
    key(&mut app_state, KeyCode::Right, KeyModifiers::NONE);
    assert_eq!(app_state.left.state.selected(), Some(grid.rows));
    key(&mut app_state, KeyCode::Left, KeyModifiers::NONE);
    assert_eq!(app_state.left.state.selected(), Some(0));
    // A page is every column shown; the cursor's column scrolls into view.
    key(&mut app_state, KeyCode::PageDown, KeyModifiers::NONE);
    let cursor = (grid.rows * grid.columns).min(150);
    assert_eq!(app_state.left.state.selected(), Some(cursor));
    draw(&mut app_state);
    let scrolled = app_state.drawn.brief[0].unwrap();
    assert!(scrolled.start > 0 && scrolled.start.is_multiple_of(scrolled.rows), "{scrolled:?}");
    assert!((scrolled.start..scrolled.start + scrolled.rows * scrolled.columns).contains(&cursor));

    // A click on the second column's third row.
    let (x, y) = (grid.area.x + grid.column_width + 2, grid.area.y + 2);
    crate::input::handle_mouse_for_tests(
        &mut app_state,
        crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
            column: x,
            row: y,
            modifiers: KeyModifiers::NONE,
        },
    );
    assert_eq!(app_state.left.state.selected(), Some(scrolled.start + scrolled.rows + 2));

    // And back to the full view, with its columns.
    key(&mut app_state, KeyCode::F(12), KeyModifiers::ALT);
    let screen = draw(&mut app_state);
    assert!(app_state.drawn.brief[0].is_none());
    assert!(screen.iter().any(|row| row.contains("Size")), "{screen:#?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The brief view's columns: as many as fit, none narrower than its least;
/// scrolled a column at a time, the cursor's near the middle and never
/// past the last.
#[test]
fn the_brief_grid_fits_its_columns_and_follows_the_cursor() {
    let area = Rect::new(0, 0, 59, 11);
    let grid = brief_grid(area, 100, 0, 8, 0);
    assert_eq!((grid.rows, grid.columns, grid.column_width, grid.start), (10, 3, 19, 0));
    // Short names, more columns; long ones, fewer - two at least, where they
    // fit, and one where not.
    assert_eq!(brief_grid(Rect::new(0, 0, 119, 11), 100, 0, 3, 0).columns, 7);
    assert_eq!(brief_grid(area, 100, 0, 30, 0).columns, 2);
    assert_eq!(brief_grid(Rect::new(0, 0, 10, 11), 100, 0, 8, 0).columns, 1);
    // Within view, it stays; past its right edge, the cursor's column comes
    // in last, and past its left, first.
    assert_eq!(brief_grid(area, 100, 25, 8, 0).start, 0);
    assert_eq!(brief_grid(area, 100, 45, 8, 0).start, 20);
    assert_eq!(brief_grid(area, 100, 45, 8, 20).start, 20);
    assert_eq!(brief_grid(area, 100, 15, 8, 20).start, 10);
    // Never past the last column, nor scrolled with nothing to scroll.
    assert_eq!(brief_grid(area, 100, 99, 8, 90).start, 70);
    assert_eq!(brief_grid(area, 5, 4, 8, 30).start, 0);
    assert_eq!(grid.entry_at(20, 3), Some(12));
    assert_eq!(grid.entry_at(20, 0), None, "the heading");
}

/// A name too long for its column keeps its start and end, where names in a
/// directory differ.
#[test]
fn a_long_name_is_cut_in_the_middle() {
    assert_eq!(cut_middle("short.txt", 12), "short.txt");
    assert_eq!(cut_middle("a-rather-long-file-name-03.txt", 15), "a-rathe…-03.txt");
    assert_eq!(display_width(&cut_middle("日本語のファイル名.txt", 9)), 9);
}

/// The brief view's space map: each entry's bar inside its own cell, sized
/// against the largest, none behind the cursor's.
#[test]
fn the_space_map_draws_a_bar_in_each_brief_cell() {
    let dir = std::env::temp_dir().join(format!("fm84-brief-space-map-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("big"), vec![0u8; 4000]).unwrap();
    std::fs::write(dir.join("small"), vec![0u8; 1000]).unwrap();
    std::fs::write(dir.join("under"), vec![0u8; 3000]).unwrap();
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.options.brief = [true, false];
    app_state.active_side = Side::Left;
    app_state.open_dir(Side::Left, dir.clone(), Some("under".as_ref()));
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
    app_state.size_all_dirs();
    render_ui(&mut terminal, &mut app_state);
    let grid = app_state.drawn.brief[0].unwrap();
    let index = |name: &str| app_state.left.children.iter().position(|child| child.name_full == name).unwrap();
    let bar = |terminal: &Terminal<ratatui::backend::TestBackend>, name: &str| {
        let cell = grid.cell(index(name) - grid.start);
        (cell.left()..cell.right()).filter(|&x| terminal.backend().buffer()[(x, cell.y)].bg == crate::display::space_bar()).count() as u16
    };
    let (big, small) = (bar(&terminal, "big"), bar(&terminal, "small"));
    assert_eq!(big, grid.column_width, "the largest fills its cell");
    assert_eq!(small, (big + 2) / 4, "a quarter of the largest");
    assert_eq!(bar(&terminal, "under"), 0, "the cursor's cell is the cursor's");
    // Nothing spills past a cell into the next column.
    let right = grid.cell(index("big") - grid.start).right();
    assert_ne!(terminal.backend().buffer()[(right, grid.cell(index("big") - grid.start).y)].bg, crate::display::space_bar());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// F11's Animation in the brief view: entries appearing in turn down the
/// columns, the cursor sliding across and down to its cell, a copy's new
/// entries glowing.
#[test]
fn animation_moves_the_brief_view_too() {
    use crate::app::{BOOT, FLASH, Flash, SLIDE};
    let dir = std::env::temp_dir().join(format!("fm84-brief-animation-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for n in 0..60 {
        std::fs::write(dir.join(format!("file{n:02}")), "x").unwrap();
    }
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.options.brief = [true, false];
    crate::display::apply(&app_state.options);
    app_state.active_side = Side::Left;
    app_state.open_dir(Side::Left, dir.clone(), None);
    app_state.open_dir(Side::Right, dir.clone(), None);
    let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
    let mut draw = |app_state: &mut AppState| {
        render_ui(&mut terminal, app_state);
        terminal.backend().buffer().clone()
    };
    let wait = |length: std::time::Duration| std::thread::sleep(length + std::time::Duration::from_millis(30));
    let text = |buffer: &ratatui::buffer::Buffer, cell: Rect| (cell.left()..cell.right()).map(|x| buffer[(x, cell.y)].symbol()).collect::<String>();
    let lit = |buffer: &ratatui::buffer::Buffer, cell: Rect| buffer[(cell.x + 4, cell.y)].bg == palette().selected_background;

    app_state.options.animation = true;
    let booting = draw(&mut app_state);
    let grid = app_state.drawn.brief[0].unwrap();
    let last = grid.shown(app_state.left.children.len()) - 1;
    assert!(!text(&booting, grid.cell(last)).contains("file"), "the last entry not up yet");
    wait(BOOT);
    let up = draw(&mut app_state);
    assert!(text(&up, grid.cell(last)).contains("file"), "all up");
    assert!(lit(&up, grid.cell(0)), "the cursor on .. to begin with");

    // A column across and five down: on the way, then there.
    let to = grid.rows + 5;
    app_state.left.state.select(Some(to));
    let sliding = draw(&mut app_state);
    assert!(!lit(&sliding, grid.cell(to)), "not there at once");
    assert!((0..to).any(|slot| lit(&sliding, grid.cell(slot))), "somewhere on the way");
    wait(SLIDE);
    let there = draw(&mut app_state);
    assert!(lit(&there, grid.cell(to)) && !lit(&there, grid.cell(0)));

    // A copy's new entries glow briefly.
    app_state.flash = Some(Flash {
        paths: std::collections::HashSet::from([dir.join("file03")]),
        started: std::time::Instant::now(),
    });
    let glowing = draw(&mut app_state);
    let (copied, beside) = (grid.cell(4), grid.cell(5));
    assert!(text(&glowing, copied).contains("file03"));
    assert_ne!(glowing[(copied.x + 4, copied.y)].bg, glowing[(beside.x + 4, beside.y)].bg, "the copy's cell lit");
    wait(FLASH);
    let faded = draw(&mut app_state);
    assert_eq!(faded[(copied.x + 4, copied.y)].bg, faded[(beside.x + 4, beside.y)].bg, "and faded out");

    app_state.options = Options::default();
    crate::display::apply(&app_state.options);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Where a download came from, in the detail lines while F11 asks for it - cut
/// from the end, so the site stays - and a link's target over it.
#[test]
fn the_detail_lines_say_where_a_download_came_from() {
    let dir = std::env::temp_dir().join(format!("fm84-origin-ui-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("paper.pdf"), "x").unwrap();

    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.open_dir(Side::Left, dir.clone(), Some("paper.pdf".as_ref()));
    app_state.refresh_cursor_detail();
    let url = format!("https://example.com/{}/paper.pdf", "deep/".repeat(40));
    app_state.cursor_detail.as_mut().unwrap().origin = Some(url);
    let screen = |app_state: &mut AppState| {
        let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
        render_ui(&mut terminal, app_state);
        let buffer = terminal.backend().buffer().clone();
        (0..30).map(|y| (0..100).map(|x| buffer[(x, y)].symbol().to_string()).collect::<String>()).collect::<Vec<_>>()
    };

    assert!(!screen(&mut app_state).iter().any(|row| row.contains("example.com")), "off by default");
    app_state.options.download_origin = true;
    let rows = screen(&mut app_state);
    let row = rows.iter().find(|row| row.contains("from https://example.com/deep/")).expect("the origin is shown");
    assert!(row.contains("..."), "a long address cut: {row}");

    app_state.cursor_detail.as_mut().unwrap().link = Some("/elsewhere/paper.pdf".to_string());
    let rows = screen(&mut app_state);
    assert!(rows.iter().any(|row| row.contains("/elsewhere/paper.pdf")) && !rows.iter().any(|row| row.contains("example.com")), "the link instead");

    std::fs::remove_dir_all(&dir).unwrap();
}

/// Drives named in the strip: whole where they fit, all cut to one length where
/// not - the drive in use named in full after them - and icons alone at the
/// last. Names shared by two mounts take their parent's; an encrypted drive
/// is marked, and a nearly full one drawn in amber.
#[test]
fn the_drive_strip_names_its_drives_as_room_allows() {
    use crate::fs_ops::{Mount, MountKind};
    let mut app_state = AppState::new();
    app_state.options = Options::default();
    app_state.options.icon_style = IconStyle::Plain;
    let mount = |path: &str, label: &str, kind, encrypted, full| Mount {
        path: path.into(),
        label: label.to_string(),
        kind,
        encrypted,
        full,
    };
    app_state.mounts = vec![
        mount("/", "/", MountKind::Ssd, true, false),
        mount("/boot", "boot", MountKind::Boot, false, false),
        mount("/media/data", "data", MountKind::Removable, false, false),
        mount("/mnt/data", "data", MountKind::Hdd, false, false),
        mount("/mnt/grimlock", "grimlock", MountKind::Hdd, false, false),
        mount("/mnt/laserbeak", "laserbeak", MountKind::Ssd, false, true),
        mount("/mnt/pcloud", "pcloud", MountKind::Cloud, false, false),
    ];
    app_state.left.dir = "/mnt/grimlock".into();
    let strip = |app_state: &AppState, width: u16| {
        let (line, _) = drive_strip(app_state, Side::Left, Rect::new(0, 0, width, 1));
        let text: String = line.spans.iter().map(|span| span.content.to_string()).collect();
        (text, line)
    };

    let (wide, line) = strip(&app_state, 120);
    for slot in [" S / * ", " B boot ", " U media/data ", " H mnt/data ", " H grimlock ", " S laserbeak ", " C pcloud "] {
        assert!(wide.contains(slot), "{slot:?} in {wide:?}");
    }
    assert_eq!(wide.matches("grimlock").count(), 1, "named in its slot, not again after: {wide:?}");
    let laserbeak = line.spans.iter().find(|span| span.content.contains("laserbeak")).unwrap();
    assert_eq!(laserbeak.style.fg, Some(crate::display::drive_led_colors().1), "nearly full, in amber");

    let (cut, _) = strip(&app_state, 60);
    assert!(cut.contains('…') && cut.ends_with(" grimlock"), "cut, the drive in use after: {cut:?}");
    assert!(cut.contains(" S / * "), "a short name stays whole: {cut:?}");

    // Cut to one column, a name is its first letter, as a drive letter.
    assert_eq!((cut_name("grimlock", 3), cut_name("grimlock", 1), cut_name("/", 1)), ("gr…".to_string(), "g".to_string(), "/".to_string()));

    let (narrow, _) = strip(&app_state, 40);
    assert!(narrow.contains("  H  ") && !narrow.contains('…') && narrow.ends_with(" grimlock"), "icons alone: {narrow:?}");
}
