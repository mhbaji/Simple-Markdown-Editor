//! Pohon folder. Isi folder baru dibaca saat folder itu dibuka.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use eframe::egui::{self, collapsing_header::CollapsingState};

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

pub enum Action {
    Open(PathBuf),
    Remove(PathBuf),
}

/// Beberapa folder sekaligus, seperti workspace di VS Code.
#[derive(Default)]
pub struct Tree {
    pub roots: Vec<PathBuf>,
    cache: HashMap<PathBuf, Vec<Entry>>,
}

impl Tree {
    /// Folder yang sudah ada tidak ditambahkan dua kali.
    pub fn add(&mut self, root: PathBuf) {
        if !self.roots.contains(&root) {
            self.roots.push(root);
        }
    }

    pub fn remove(&mut self, root: &Path) {
        self.roots.retain(|r| r != root);
        self.cache.clear();
    }

    pub fn refresh(&mut self) {
        self.cache.clear();
    }

    /// Folder yang memuat `file`, atau folder pertama.
    pub fn root_for(&self, file: Option<&Path>) -> Option<&PathBuf> {
        file.and_then(|f| {
            // Bila folder bersarang, yang paling dalam yang dipakai.
            self.roots
                .iter()
                .filter(|r| f.starts_with(r))
                .max_by_key(|r| r.components().count())
        })
        .or_else(|| self.roots.first())
    }

    /// Mengembalikan file yang diklik atau folder yang ingin dikeluarkan.
    pub fn show(&mut self, ui: &mut egui::Ui, active: Option<&Path>) -> Option<Action> {
        let mut action = None;
        for root in self.roots.clone() {
            let name = root
                .file_name()
                .map_or_else(|| root.to_string_lossy(), |n| n.to_string_lossy())
                .into_owned();
            ui.push_id(&root, |ui| {
                let id = ui.make_persistent_id("root");
                CollapsingState::load_with_default_open(ui.ctx(), id, true)
                    .show_header(ui, |ui| {
                        ui.strong(&name).on_hover_text(root.to_string_lossy());
                        if ui
                            .small_button("×")
                            .on_hover_text("Keluarkan folder ini (file tidak dihapus)")
                            .clicked()
                        {
                            action = Some(Action::Remove(root.clone()));
                        }
                    })
                    .body(|ui| self.show_dir(ui, &root, active, &mut action));
            });
        }
        action
    }

    fn show_dir(&mut self, ui: &mut egui::Ui, dir: &Path, active: Option<&Path>, action: &mut Option<Action>) {
        let entries = self.cache.entry(dir.to_path_buf()).or_insert_with(|| list(dir)).clone();
        if entries.is_empty() {
            ui.weak("(tidak ada file teks)");
        }
        for e in entries {
            if e.dir {
                egui::CollapsingHeader::new(&e.name)
                    .id_salt(&e.path)
                    .show(ui, |ui| self.show_dir(ui, &e.path, active, action));
            } else if ui
                .selectable_label(active == Some(e.path.as_path()), &e.name)
                .clicked()
            {
                *action = Some(Action::Open(e.path));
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

    #[test]
    fn banyak_folder() {
        let mut t = Tree::default();
        for p in ["/a", "/b", "/a", "/a/dalam"] {
            t.add(p.into());
        }
        assert_eq!(t.roots.len(), 3);
        assert_eq!(t.root_for(Some(Path::new("/b/x.md"))), Some(&PathBuf::from("/b")));
        assert_eq!(t.root_for(Some(Path::new("/a/dalam/x.md"))), Some(&PathBuf::from("/a/dalam")));
        assert_eq!(t.root_for(None), Some(&PathBuf::from("/a")));
        t.remove(Path::new("/a"));
        assert_eq!(t.roots, [PathBuf::from("/b"), PathBuf::from("/a/dalam")]);
    }
}
