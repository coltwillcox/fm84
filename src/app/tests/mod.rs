use super::{AppState, Item, Side, prune_selection, recentre, slot_at};
use crate::options::Options;
use std::collections::HashSet;

mod basket;
mod dossier;
mod duplicates;
mod ghosts;
mod git;
mod impostors;
mod info_column;
mod jobs;
mod jumps;
mod panels;
mod scores;
mod selection;
mod settings;
mod trash;
mod tree;
mod undo;
mod viewing;

fn row(name: &str) -> Item {
    Item {
        name_os: name.into(),
        name_full: name.to_string(),
        name: name.to_string(),
        extension: String::new(),
        is_dir: false,
        is_symlink: false,
        size: String::new(),
        size_bytes: 0,
        modified_at: None,
        attributes: String::new(),
    }
}
