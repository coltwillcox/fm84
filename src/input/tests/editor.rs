//! Saving and replacing in the editor, from the keys.

use super::*;

/// A save asks first when something else wrote the file since it was read: O
/// overwrites, R reloads, Esc goes back. The editor's own saves never ask, and
/// a deleted file is reported.
#[test]
fn a_save_asks_before_writing_over_changes_made_elsewhere() {
    let path = std::env::temp_dir().join(format!("fm84-disk-changed-{}.txt", std::process::id()));
    std::fs::write(&path, "one\n").unwrap();
    let mut app_state = AppState::new();
    app_state.open_editor(path.clone()).unwrap();
    let ctrl_s = |app_state: &mut AppState| handle_key(app_state, KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    let asked = |app_state: &AppState| matches!(app_state.dialog, Some(Dialog::DiskChanged { .. }));

    // Its own saves, one after another, never ask.
    press(&mut app_state, KeyCode::Char('A'));
    ctrl_s(&mut app_state);
    press(&mut app_state, KeyCode::Char('B'));
    ctrl_s(&mut app_state);
    assert!(!asked(&app_state));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "ABone\n");

    // Written elsewhere: the save asks, and writes nothing yet.
    std::fs::write(&path, "written elsewhere\n").unwrap();
    press(&mut app_state, KeyCode::Char('C'));
    ctrl_s(&mut app_state);
    assert!(asked(&app_state));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "written elsewhere\n");
    // Esc returns to editing, and the next save asks again.
    press(&mut app_state, KeyCode::Esc);
    assert!(app_state.dialog.is_none() && app_state.editor_is_modified());
    press(&mut app_state, KeyCode::F(2));
    assert!(asked(&app_state));
    // O overwrites, and later saves are its own again.
    press(&mut app_state, KeyCode::Char('o'));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "ABCone\n");
    press(&mut app_state, KeyCode::Char('D'));
    ctrl_s(&mut app_state);
    assert!(!asked(&app_state));

    // R reloads, discarding the edits.
    std::fs::write(&path, "theirs\nand more\n").unwrap();
    press(&mut app_state, KeyCode::Char('E'));
    ctrl_s(&mut app_state);
    press(&mut app_state, KeyCode::Char('r'));
    let state = app_state.editor().unwrap();
    assert_eq!(state.lines, ["theirs", "and more", ""]);
    assert!(!state.modified);

    // From the question on quitting: once answered, the editor closes.
    std::fs::write(&path, "again elsewhere\n").unwrap();
    press(&mut app_state, KeyCode::Char('F'));
    press(&mut app_state, KeyCode::Esc);
    press(&mut app_state, KeyCode::Char('y'));
    assert!(asked(&app_state) && app_state.is_editing());
    press(&mut app_state, KeyCode::Char('o'));
    assert!(!app_state.is_editing());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "Ftheirs\nand more\n");

    // Deleted: said so, nothing to reload, and O writes it back.
    app_state.open_editor(path.clone()).unwrap();
    std::fs::remove_file(&path).unwrap();
    press(&mut app_state, KeyCode::Char('G'));
    ctrl_s(&mut app_state);
    assert!(matches!(app_state.dialog, Some(Dialog::DiskChanged { now: None, .. })));
    press(&mut app_state, KeyCode::Char('r'));
    assert!(asked(&app_state), "nothing there to reload");
    press(&mut app_state, KeyCode::Char('o'));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "GFtheirs\nand more\n");
    std::fs::remove_file(&path).unwrap();
}

/// Ctrl+R and F4 replace in the editor; Y replaces, Enter does nothing, and Esc
/// stops, saying how many were done.
#[test]
fn replace_is_driven_from_the_keys() {
    let path = std::env::temp_dir().join(format!("fm84-replace-keys-{}.txt", std::process::id()));
    std::fs::write(&path, "cat cat cat").unwrap();
    let mut app_state = AppState::new();
    app_state.open_editor(path.clone()).unwrap();
    let answer = |app_state: &mut AppState, text: &str| {
        app_state.dialog_input().unwrap().set(text.to_string());
        press(app_state, KeyCode::Enter);
    };

    handle_key(&mut app_state, KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL));
    answer(&mut app_state, "cat");
    answer(&mut app_state, "dog");
    press(&mut app_state, KeyCode::Enter);
    assert!(matches!(app_state.dialog, Some(Dialog::Replacing { replaced: 0, .. })), "Enter is not an answer");
    press(&mut app_state, KeyCode::Char('y'));
    press(&mut app_state, KeyCode::Esc);
    assert!(app_state.dialog.is_none());
    assert_eq!(app_state.editor().unwrap().lines, ["dog cat cat"]);
    assert_eq!(app_state.find_note.as_deref(), Some("Replaced 1"));

    // F4 offers the last term and replacement again.
    press(&mut app_state, KeyCode::F(4));
    assert_eq!(app_state.dialog_input().unwrap().text, "cat");
    press(&mut app_state, KeyCode::Enter);
    assert_eq!(app_state.dialog_input().unwrap().text, "dog");
    press(&mut app_state, KeyCode::Enter);
    press(&mut app_state, KeyCode::Char('a'));
    assert_eq!(app_state.editor().unwrap().lines, ["dog dog dog"]);
    std::fs::remove_file(path).unwrap();
}

/// An editor on `text`, in a file with the name's extension, with default
/// options.
fn editing(name: &str, text: &str) -> (AppState, std::path::PathBuf) {
    let path = std::env::temp_dir().join(format!("fm84-lines-{}-{name}", std::process::id()));
    std::fs::write(&path, text).unwrap();
    let mut app_state = AppState::new();
    app_state.options = crate::options::Options::default();
    app_state.open_editor(path.clone()).unwrap();
    app_state.drawn.editor_viewport_height = 20;
    (app_state, path)
}

fn put(app_state: &mut AppState, line: usize, col: usize) {
    let state = app_state.editor_mut().unwrap();
    state.selection_anchor = None;
    state.cursor_line = line;
    state.cursor_col = col;
}

fn lines(app_state: &AppState) -> Vec<String> {
    app_state.editor().unwrap().lines.clone()
}

/// Enter carries the indent up to the cursor, and leaves no whitespace-only
/// line. One Ctrl+Z undoes it.
#[test]
fn enter_keeps_the_indent() {
    let (mut app_state, path) = editing("indent.rs", "fn main() {\n    let x = 1;\n\tif x {\n}\n");
    put(&mut app_state, 1, 14);
    press(&mut app_state, KeyCode::Enter);
    assert_eq!(lines(&app_state)[2], "    ");
    assert_eq!(app_state.editor().unwrap().cursor_col, 4);
    // Typing, then Enter again on an indent-only line: the old one is emptied,
    // the new one indented.
    press(&mut app_state, KeyCode::Enter);
    assert_eq!(&lines(&app_state)[1..4], ["    let x = 1;", "", "    "]);
    // Tabs carry as tabs; inside an indent, only up to the cursor.
    put(&mut app_state, 4, 6);
    press(&mut app_state, KeyCode::Enter);
    assert_eq!(&lines(&app_state)[4..6], ["\tif x ", "\t{"]);
    put(&mut app_state, 1, 2);
    press(&mut app_state, KeyCode::Enter);
    assert_eq!(&lines(&app_state)[1..3], ["", "    let x = 1;"]);
    handle_key(&mut app_state, KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL));
    assert_eq!(&lines(&app_state)[1..3], ["    let x = 1;", ""]);
    std::fs::remove_file(path).unwrap();
}

/// Tab on selected lines indents each, Shift+Tab outdents them - or the
/// cursor's line - and blank ones are left alone.
#[test]
fn tab_and_shift_tab_indent_the_lines_selected() {
    let (mut app_state, path) = editing("tabs.py", "def f():\nreturn 1\n\nx = 2\ny = 3\n");
    // Lines 1 to 3; the selection ends at the start of line 4, which is not
    // included.
    let state = app_state.editor_mut().unwrap();
    state.selection_anchor = Some((1, 3));
    state.cursor_line = 4;
    state.cursor_col = 0;
    press(&mut app_state, KeyCode::Tab);
    assert_eq!(lines(&app_state), ["def f():", "    return 1", "", "    x = 2", "y = 3", ""]);
    // Still wholly selected, for another press.
    assert_eq!(app_state.editor().unwrap().selection(), Some(((1, 0), (3, 9))));
    press(&mut app_state, KeyCode::Tab);
    assert_eq!(lines(&app_state)[1], "        return 1");
    handle_key(&mut app_state, KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT));
    assert_eq!(lines(&app_state)[3], "    x = 2");
    // Without a selection: the cursor's line, the cursor moving with it.
    put(&mut app_state, 1, 6);
    handle_key(&mut app_state, KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT));
    assert_eq!(lines(&app_state)[1], "return 1");
    assert_eq!(app_state.editor().unwrap().cursor_col, 2);
    // Tab with nothing selected still types a tab.
    put(&mut app_state, 4, 0);
    press(&mut app_state, KeyCode::Tab);
    assert_eq!(lines(&app_state)[4], "\ty = 3");
    std::fs::remove_file(path).unwrap();

    // A tab-indented file is indented with tabs.
    let (mut app_state, path) = editing("tabs.go", "func f() {\n\treturn\n}\n");
    let state = app_state.editor_mut().unwrap();
    state.selection_anchor = Some((0, 0));
    state.cursor_line = 2;
    state.cursor_col = 1;
    press(&mut app_state, KeyCode::Tab);
    assert_eq!(lines(&app_state), ["\tfunc f() {", "\t\treturn", "\t}", ""]);
    std::fs::remove_file(path).unwrap();
}

/// Ctrl+/ (Ctrl+7 in most terminals) comments the lines with the file's own
/// marker at the shallowest indent, and uncomments them.
#[test]
fn ctrl_slash_comments_and_uncomments() {
    let (mut app_state, path) = editing("comment.rs", "fn f() {\n    one();\n\n        two();\n}\n");
    let state = app_state.editor_mut().unwrap();
    state.selection_anchor = Some((1, 2));
    state.cursor_line = 3;
    state.cursor_col = 4;
    handle_key(&mut app_state, KeyEvent::new(KeyCode::Char('7'), KeyModifiers::CONTROL));
    assert_eq!(&lines(&app_state)[1..4], ["    // one();", "", "    //     two();"]);
    handle_key(&mut app_state, KeyEvent::new(KeyCode::Char('/'), KeyModifiers::CONTROL));
    assert_eq!(&lines(&app_state)[1..4], ["    one();", "", "        two();"]);
    // Some commented and some not: all are commented.
    put(&mut app_state, 1, 4);
    handle_key(&mut app_state, KeyEvent::new(KeyCode::Char('/'), KeyModifiers::CONTROL));
    assert_eq!(lines(&app_state)[1], "    // one();");
    assert_eq!(app_state.editor().unwrap().cursor_col, 7, "the cursor stays on the code");
    std::fs::remove_file(path).unwrap();

    // With the file's own marker.
    for (name, mark) in [("x.py", "#"), ("x.lua", "--"), ("x.ini", ";"), ("Makefile", "#")] {
        let (mut app_state, path) = editing(name, "a\n");
        handle_key(&mut app_state, KeyEvent::new(KeyCode::Char('7'), KeyModifiers::CONTROL));
        assert_eq!(lines(&app_state)[0], format!("{mark} a"), "{name}");
        std::fs::remove_file(path).unwrap();
    }

    // Whitespace other than space or tab is not indent: the line is commented
    // as it stands.
    let (mut app_state, path) = editing("nbsp.py", "\u{a0}# a\n");
    handle_key(&mut app_state, KeyEvent::new(KeyCode::Char('7'), KeyModifiers::CONTROL));
    assert_eq!(lines(&app_state)[0], "# \u{a0}# a");
    std::fs::remove_file(path).unwrap();
}

/// Alt+R in the prompt makes the term a regular expression: found and replaced
/// as one, $1 and so on taken from each match.
#[test]
fn find_and_replace_by_regular_expression() {
    let (mut app_state, path) = editing("regex.txt", "width = 10\nheight = 200\nname = x\n");
    let ctrl = |app_state: &mut AppState, c: char| handle_key(app_state, KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL));
    let typed = |app_state: &mut AppState, text: &str| {
        let input = app_state.dialog_input().unwrap();
        input.set(text.to_string());
        press(app_state, KeyCode::Enter);
    };
    ctrl(&mut app_state, 'f');
    handle_key(&mut app_state, KeyEvent::new(KeyCode::Char('r'), KeyModifiers::ALT));
    assert!(app_state.recall.find_regex);
    typed(&mut app_state, r"\d{3}");
    assert_eq!(app_state.editor().unwrap().selection(), Some(((1, 9), (1, 12))));

    // An invalid expression is reported, and asked for again.
    ctrl(&mut app_state, 'f');
    typed(&mut app_state, "(unclosed");
    assert!(app_state.error.as_deref().is_some_and(|error| error.starts_with("Not a regular expression")));
    assert!(matches!(app_state.dialog, Some(Dialog::Prompt(PromptKind::Find, _))));
    app_state.error = None;
    press(&mut app_state, KeyCode::Esc);

    // Replace all, swapping the groups.
    put(&mut app_state, 0, 0);
    ctrl(&mut app_state, 'r');
    typed(&mut app_state, r"^(\w+) = (\d+)$");
    typed(&mut app_state, "$2 is $1");
    press(&mut app_state, KeyCode::Char('a'));
    assert_eq!(lines(&app_state), ["10 is width", "200 is height", "name = x", ""]);
    // As one undo step.
    ctrl(&mut app_state, 'z');
    assert_eq!(lines(&app_state)[0], "width = 10");
    // Back to text: the same term finds nothing, as a regex would have.
    ctrl(&mut app_state, 'f');
    handle_key(&mut app_state, KeyEvent::new(KeyCode::Char('r'), KeyModifiers::ALT));
    typed(&mut app_state, r"\d{3}");
    assert!(app_state.find_note.as_deref().is_some_and(|note| note.starts_with("Not found")));
    std::fs::remove_file(path).unwrap();

    // $0 is the match within its line, \B and all: "cat" alone has a word
    // boundary before it, "concat" does not.
    let (mut app_state, path) = editing("boundary.txt", "concat cat\n");
    ctrl(&mut app_state, 'r');
    handle_key(&mut app_state, KeyEvent::new(KeyCode::Char('r'), KeyModifiers::ALT));
    typed(&mut app_state, r"\Bcat");
    typed(&mut app_state, "[$0]");
    press(&mut app_state, KeyCode::Char('a'));
    assert_eq!(lines(&app_state)[0], "con[cat] cat");
    std::fs::remove_file(path).unwrap();
}

/// F4 on a binary edits its bytes: two hex digits make a byte, Tab goes to
/// the characters, Ctrl+Z takes a byte back, Ctrl+G goes to an offset, and
/// F2 writes the file - the same length, every other byte as it was.
#[test]
fn a_binary_is_edited_as_bytes_from_the_keys() {
    let path = std::env::temp_dir().join(format!("fm84-hex-keys-{}.bin", std::process::id()));
    let original: Vec<u8> = (0..40).collect();
    std::fs::write(&path, &original).unwrap();
    let mut app_state = AppState::new();
    app_state.open_editor(path.clone()).unwrap();
    app_state.drawn.hex_per_line = 16;
    let ctrl = |app_state: &mut AppState, c: char| handle_key(app_state, KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL));
    let bytes = |app_state: &AppState| app_state.hex_edit().unwrap().bytes.clone();

    for c in "ff0".chars() {
        press(&mut app_state, KeyCode::Char(c));
    }
    // Not a hex digit: nothing.
    press(&mut app_state, KeyCode::Char('g'));
    press(&mut app_state, KeyCode::Char('A'));
    assert_eq!(bytes(&app_state)[..3], [0xff, 0x0a, 0x02]);
    assert!(app_state.editor_is_modified());

    press(&mut app_state, KeyCode::Tab);
    press(&mut app_state, KeyCode::Char('Z'));
    assert_eq!(bytes(&app_state)[2], b'Z');
    ctrl(&mut app_state, 'z');
    assert_eq!(bytes(&app_state)[2], 0x02);
    assert_eq!(app_state.hex_edit().unwrap().cursor, 2);

    // Down a row of sixteen, then to an offset in hex.
    press(&mut app_state, KeyCode::Down);
    assert_eq!(app_state.hex_edit().unwrap().cursor, 18);
    ctrl(&mut app_state, 'g');
    for c in "0x20".chars() {
        press(&mut app_state, KeyCode::Char(c));
    }
    press(&mut app_state, KeyCode::Enter);
    assert_eq!(app_state.hex_edit().unwrap().cursor, 32);
    press(&mut app_state, KeyCode::Char('!'));

    // Esc asks first; F2 writes.
    press(&mut app_state, KeyCode::Esc);
    assert!(matches!(app_state.dialog, Some(Dialog::SaveChanges { then_quit: false })));
    press(&mut app_state, KeyCode::Esc);
    press(&mut app_state, KeyCode::F(2));
    let mut expected = original.clone();
    expected[..2].copy_from_slice(&[0xff, 0x0a]);
    expected[32] = b'!';
    assert_eq!(std::fs::read(&path).unwrap(), expected);
    assert!(!app_state.editor_is_modified());

    // Find has nothing to search in bytes; Esc now leaves at once.
    ctrl(&mut app_state, 'f');
    assert!(app_state.dialog.is_none());
    press(&mut app_state, KeyCode::Esc);
    assert!(!app_state.is_editing());
    std::fs::remove_file(path).unwrap();
}

/// A save over bytes something else changed asks first, as for text.
#[test]
fn a_hex_save_asks_before_writing_over_changes_made_elsewhere() {
    let path = std::env::temp_dir().join(format!("fm84-hex-disk-{}.bin", std::process::id()));
    std::fs::write(&path, [0u8, 1, 2]).unwrap();
    let mut app_state = AppState::new();
    app_state.open_editor(path.clone()).unwrap();
    std::fs::write(&path, [9u8, 9, 9, 9]).unwrap();
    press(&mut app_state, KeyCode::Char('7'));
    press(&mut app_state, KeyCode::Char('7'));
    press(&mut app_state, KeyCode::F(2));
    assert!(matches!(app_state.dialog, Some(Dialog::DiskChanged { .. })));
    // R reloads what is there now.
    press(&mut app_state, KeyCode::Char('r'));
    assert_eq!(app_state.hex_edit().unwrap().bytes, [9, 9, 9, 9]);
    assert!(!app_state.editor_is_modified());
    std::fs::remove_file(path).unwrap();
}
