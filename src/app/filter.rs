//! Ctrl+S: narrow a panel to the entries a pattern matches, as it is typed.

use super::*;

/// A panel narrowed by a pattern. It belongs to the directory it was typed in,
/// and is dropped once the panel moves.
pub struct PanelFilter {
    pub dir: PathBuf,
    pub text: String,
    glob: crate::glob::Glob,
    /// All the directory's entries, so the pattern can change without
    /// rereading.
    all: Vec<Item>,
}

impl PanelFilter {
    /// The `items` the pattern keeps, plus the parent entry as the way out.
    fn keep(&self, items: &[Item]) -> Vec<Item> {
        items.iter().filter(|item| item.is_parent() || self.glob.matches(&item.name_full, item.is_dir)).cloned().collect()
    }
}

impl AppState {
    pub fn filter(&self, side: Side) -> Option<&PanelFilter> {
        self.panel(side).filter.as_ref()
    }

    /// Ctrl+S: ask for the pattern, starting from the current one. Esc restores
    /// it.
    pub fn open_filter_prompt(&mut self) {
        let text = self.filter(self.active_side).map(|filter| filter.text.clone()).unwrap_or_default();
        let mut input = TextInput::new();
        input.set(text.clone());
        self.filter_before = text;
        self.dialog = Some(Dialog::Prompt(PromptKind::Filter, input));
    }

    /// Esc on the prompt: restore the previous pattern.
    pub fn cancel_filter_prompt(&mut self) {
        self.dialog = None;
        let before = std::mem::take(&mut self.filter_before);
        self.set_filter(self.active_side, &before);
    }

    /// Narrow the panel to what `text` matches, or show everything for an empty
    /// pattern. The cursor stays on its entry while visible, else goes to the
    /// first match. Hidden entries are deselected, so a copy or delete never
    /// takes what cannot be seen.
    pub fn set_filter(&mut self, side: Side, text: &str) {
        let panel = self.panel(side);
        let (dir, children, state) = (&panel.dir, &panel.children, &panel.state);
        let cursor = state.selected().and_then(|index| children.get(index)).map(|item| item.name_os.clone());
        let dir = dir.clone();
        let all = match self.panel_mut(side).filter.take() {
            Some(filter) => filter.all,
            None => std::mem::take(&mut self.panel_mut(side).children),
        };
        let items = match crate::glob::Glob::filter(text) {
            Some(glob) => {
                let filter = PanelFilter { dir, text: text.to_string(), glob, all };
                let items = filter.keep(&filter.all);
                self.panel_mut(side).filter = Some(filter);
                items
            }
            None => all,
        };
        let index = cursor.and_then(|name| items.iter().position(|item| item.name_os == name)).or_else(|| items.iter().position(|item| !item.is_parent())).unwrap_or(0);
        let panel = self.panel_mut(side);
        let (children, state, selected) = (&mut panel.children, &mut panel.state, &mut panel.selected);
        *children = items;
        state.select(Some(index));
        prune_selection(selected, children);
        self.search_clear();
        self.preview = None;
        self.cursor_detail = None;
    }

    /// A fresh listing of `found`, narrowed by the panel's filter if it still
    /// applies; the filter is dropped if the panel moved.
    pub(super) fn filter_listing(&mut self, side: Side, found: &Path, items: Vec<Item>) -> Vec<Item> {
        let slot = &mut self.panel_mut(side).filter;
        match slot {
            Some(filter) if filter.dir == found => {
                let kept = filter.keep(&items);
                filter.all = items;
                kept
            }
            _ => {
                *slot = None;
                items
            }
        }
    }

    /// The filter text as it is typed.
    pub fn filter_typed(&mut self) {
        if let Some(Dialog::Prompt(PromptKind::Filter, input)) = &self.dialog {
            let text = input.text.clone();
            self.set_filter(self.active_side, &text);
        }
    }
}
