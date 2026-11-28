//! Alt+A: permissions, owner, group and modified time.

use super::*;

/// Alt+A's form. Each field opens on what all entries share, or empty where
/// they differ; a field left as it opened, or emptied, changes nothing.
pub struct AttributesForm {
    pub items: Vec<(PathBuf, bool)>,
    /// Each entry's original mode, for applying a symbolic mode.
    pub modes: Vec<u32>,
    pub fields: Vec<AttributeField>,
    pub focus: usize,
}

pub struct AttributeField {
    pub kind: AttributeKind,
    pub input: TextInput,
    pub opened: String,
}

impl AttributeField {
    /// What was typed, if it is a change.
    fn changed(&self) -> Option<&str> {
        let text = self.input.text.trim();
        (!text.is_empty() && text != self.opened.trim()).then_some(text)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AttributeKind {
    Mode,
    /// Only where files have an owner and group: not on Windows.
    #[cfg(unix)]
    Owner,
    #[cfg(unix)]
    Group,
    Modified,
}

impl AttributeKind {
    pub fn label(self) -> &'static str {
        match self {
            AttributeKind::Mode => t!("Mode"),
            #[cfg(unix)]
            AttributeKind::Owner => t!("Owner"),
            #[cfg(unix)]
            AttributeKind::Group => t!("Group"),
            AttributeKind::Modified => t!("Modified"),
        }
    }
}

impl AppState {
    /// Alt+A on the chosen entries. Only the modified time where there are no
    /// Unix permissions and owners.
    pub fn open_attributes(&mut self, items: Vec<(PathBuf, bool)>) {
        let mut metadata = Vec::with_capacity(items.len());
        for (path, _) in &items {
            match std::fs::metadata(path) {
                Ok(found) => metadata.push(found),
                Err(e) => {
                    self.display_error(t!("Cannot read {path}: {e}", path = path.display(), e));
                    return;
                }
            }
        }
        // What they all share, or nothing where they differ.
        let common = |value: &dyn Fn(&std::fs::Metadata) -> String| {
            let first = metadata.first().map(value).unwrap_or_default();
            if metadata.iter().all(|found| value(found) == first) { first } else { String::new() }
        };
        let modified = |found: &std::fs::Metadata| found.modified().map(crate::attributes::format_time).unwrap_or_default();

        let mut values = Vec::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            values.push((AttributeKind::Mode, common(&|found| format!("{:o}", found.permissions().mode() & 0o7777))));
            values.push((AttributeKind::Owner, common(&|found| crate::fs_ops::user_name(found.uid()))));
            values.push((AttributeKind::Group, common(&|found| crate::fs_ops::group_name(found.gid()))));
        }
        values.push((AttributeKind::Modified, common(&modified)));

        #[cfg(unix)]
        let modes = {
            use std::os::unix::fs::PermissionsExt;
            metadata.iter().map(|found| found.permissions().mode()).collect()
        };
        #[cfg(not(unix))]
        let modes = Vec::new();

        let fields = values
            .into_iter()
            .map(|(kind, opened)| {
                let mut input = TextInput::new();
                input.set(opened.clone());
                AttributeField { kind, input, opened }
            })
            .collect();
        self.dialog = Some(Dialog::Attributes(Box::new(AttributesForm { items, modes, fields, focus: 0 })));
    }

    /// Tab/Shift+Tab, Down/Up: the next or previous field, wrapping round.
    pub fn attributes_switch_field(&mut self, forward: bool) {
        if let Some(Dialog::Attributes(form)) = &mut self.dialog {
            let count = form.fields.len();
            form.focus = if forward { (form.focus + 1) % count } else { (form.focus + count - 1) % count };
        }
    }

    /// A click on a field focuses it, and puts the cursor at the click when
    /// the text fits.
    pub fn attributes_click(&mut self, column: u16, row: u16) {
        let Some(index) = self.drawn.attribute_rows.iter().position(|(cell, _)| cell.contains(Position::new(column, row))) else {
            return;
        };
        let (cell, text_x) = self.drawn.attribute_rows[index];
        if let Some(Dialog::Attributes(form)) = &mut self.dialog
            && let Some(field) = form.fields.get_mut(index)
        {
            form.focus = index;
            let room = cell.right().saturating_sub(text_x) as usize;
            if crate::utils::display_width(&field.input.text) < room {
                field.input.cursor_to_column(column.saturating_sub(text_x) as usize);
            }
        }
    }

    /// Enter: apply the changes. Unreadable input is reported before anything
    /// changes, and the form stays open to fix it. An entry that refuses is
    /// skipped, and the rest still change.
    pub fn apply_attributes(&mut self) {
        let Some(Dialog::Attributes(form)) = &self.dialog else {
            return;
        };
        let mut change = crate::attributes::Change::default();
        for field in &form.fields {
            let Some(text) = field.changed() else {
                continue;
            };
            let read = match field.kind {
                AttributeKind::Mode => crate::attributes::ModeChange::parse(text).map(|mode| change.mode = Some(mode)),
                #[cfg(unix)]
                AttributeKind::Owner => crate::fs_ops::user_id(text).map(|uid| change.owner = Some(uid)).ok_or_else(|| t!("No such user: {text}", text)),
                #[cfg(unix)]
                AttributeKind::Group => crate::fs_ops::group_id(text).map(|gid| change.group = Some(gid)).ok_or_else(|| t!("No such group: {text}", text)),
                AttributeKind::Modified => crate::attributes::parse_time(text).map(|time| change.modified = Some(time)),
            };
            if let Err(e) = read {
                self.display_error(e);
                return;
            }
        }
        let Some(Dialog::Attributes(form)) = self.dialog.take() else {
            return;
        };
        if change.is_empty() {
            return;
        }

        let mut failed = Vec::new();
        for (path, is_dir) in &form.items {
            if let Err(e) = change.apply(path, *is_dir) {
                failed.push(format!("{}: {}", path.display(), e));
            }
        }
        self.reload_panel(Side::Left, None);
        self.reload_panel(Side::Right, None);
        match failed.len() {
            0 => {}
            1 if form.items.len() == 1 => self.display_error(t!("Cannot change {what}", what = failed[0])),
            count => self.display_error(t!("Could not change {count} of {total}. {first}", count, total = form.items.len(), first = failed[0])),
        }
    }
}
