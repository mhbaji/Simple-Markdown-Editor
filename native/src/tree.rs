//! Pohon folder. Isi folder baru dibaca saat folder itu dibuka.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use eframe::egui;

use crate::doc::is_text_file;

#[derive(Clone)]
struct Entry {
    path: PathBuf,
    name: String,
    dir: bool,
}

fn list(dir: &Path) -> Vec<Entry> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries: Vec<Entry> = read
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = e.path();
            let dir = path.is_dir();
            let hidden = name.starts_with('.') || (dir && matches!(name.as_str(), "node_modules" | "target"));
            (!hidden && (dir || is_text_file(&path))).then_some(Entry { path, name, dir })
        })
        .collect();
    entries.sort_by_cached_key(|e| (!e.dir, e.name.to_lowercase()));
    entries
}

#[derive(Default)]
pub struct Tree {
    pub root: Option<PathBuf>,
    cache: HashMap<PathBuf, Vec<Entry>>,
}

impl Tree {
    pub fn open(&mut self, root: PathBuf) {
        self.root = Some(root);
        self.cache.clear();
    }

    pub fn refresh(&mut self) {
        self.cache.clear();
    }

    /// Mengembalikan file yang diklik.
    pub fn show(&mut self, ui: &mut egui::Ui, active: Option<&Path>) -> Option<PathBuf> {
        let root = self.root.clone()?;
        let mut clicked = None;
        self.show_dir(ui, &root, active, &mut clicked);
        clicked
    }

    fn show_dir(&mut self, ui: &mut egui::Ui, dir: &Path, active: Option<&Path>, clicked: &mut Option<PathBuf>) {
        let entries = self.cache.entry(dir.to_path_buf()).or_insert_with(|| list(dir)).clone();
        if entries.is_empty() {
            ui.weak("(tidak ada file teks)");
        }
        for e in entries {
            if e.dir {
                egui::CollapsingHeader::new(&e.name)
                    .id_salt(&e.path)
                    .show(ui, |ui| self.show_dir(ui, &e.path, active, clicked));
            } else if ui
                .selectable_label(active == Some(e.path.as_path()), &e.name)
                .clicked()
            {
                *clicked = Some(e.path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_dulu_lalu_file_teks_saja() {
        let d = std::env::temp_dir().join(format!("smd-tree-{}", std::process::id()));
        for sub in ["zsub", ".git", "node_modules"] {
            fs::create_dir_all(d.join(sub)).unwrap();
        }
        for f in ["b.md", "A.md", "x.png"] {
            fs::write(d.join(f), "").unwrap();
        }
        let names: Vec<_> = list(&d).into_iter().map(|e| e.name).collect();
        assert_eq!(names, ["zsub", "A.md", "b.md"]);
    }
}
