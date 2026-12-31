use std::{
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    sync::mpsc,
};

use eframe::egui::{
    self, Key, Modifiers, text::CCursor, text::CCursorRange, text::CharIndex, text::LayoutJob,
    text_edit::TextEditState,
};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};

use crate::{
    doc::{Document, SaveError, join_relative},
    highlight, instance, preview,
    tree::{Action, Tree},
    viewer::{self, Kind, Rendered},
};

const FONT_SIZE: f32 = 14.0;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Read,
    Split,
    Edit,
}

enum Dialog {
    CloseTab(u64),
    Changed(u64),
    Quit,
    Error(String),
}

#[derive(Default)]
struct Find {
    open: bool,
    focus: bool,
    query: String,
    replace: String,
}

pub struct App {
    docs: Vec<Document>,
    active: usize,
    next_id: u64,
    tree: Tree,
    sidebar: bool,
    mode: Mode,
    dialog: Option<Dialog>,
    quitting: bool,
    find: Find,
    scroll_to_cursor: bool,
    /// Posisi awal tiap baris file besar (id dokumen, daftar posisi).
    lines: Option<(u64, Vec<usize>)>,
    jump_line: Option<usize>,
    /// Lanjutan pencarian di file besar: (id dokumen, posisi byte).
    found: (u64, usize),
    md_cache: CommonMarkCache,
    /// Hasil pewarnaan dan pratinjau terakhir, agar tidak dihitung tiap frame.
    job: Option<(u64, LayoutJob)>,
    rendered: Option<(u64, Rendered)>,
    title: String,
    theme: egui::ThemePreference,
    /// File kiriman dari peluncuran berikutnya (klik dua kali saat sudah terbuka).
    incoming: mpsc::Receiver<Vec<PathBuf>>,
}

fn hash_of(value: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    value.hash(&mut h);
    h.finish()
}

/// Pakai font bawaan Windows bila ada, agar tampilan dan simbolnya lebih baik.
fn system_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (file, family) in [
        ("segoeui.ttf", egui::FontFamily::Proportional),
        ("consola.ttf", egui::FontFamily::Monospace),
    ] {
        if let Ok(bytes) = std::fs::read(Path::new("C:\\Windows\\Fonts").join(file)) {
            fonts
                .font_data
                .insert(file.into(), egui::FontData::from_owned(bytes).into());
            fonts.families.entry(family).or_default().insert(0, file.into());
        }
    }
    ctx.set_fonts(fonts);
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        args: Vec<PathBuf>,
        primary: Option<instance::Primary>,
    ) -> Self {
        let (sender, incoming) = mpsc::channel();
        if let Some(primary) = primary {
            let ctx = cc.egui_ctx.clone();
            primary.serve(sender, move || ctx.request_repaint());
        }
        egui_extras::install_image_loaders(&cc.egui_ctx);
        system_fonts(&cc.egui_ctx);
        cc.egui_ctx.all_styles_mut(|style| {
            use egui::TextStyle::{Body, Button, Heading, Monospace};
            for (name, size) in [(Body, 14.5), (Button, 14.0), (Monospace, 13.5), (Heading, 26.0)] {
                if let Some(font) = style.text_styles.get_mut(&name) {
                    font.size = size;
                }
            }
        });
        let mut app = Self {
            docs: Vec::new(),
            active: 0,
            next_id: 1,
            tree: Tree::default(),
            sidebar: true,
            mode: Mode::Split,
            dialog: None,
            quitting: false,
            find: Find::default(),
            scroll_to_cursor: false,
            lines: None,
            jump_line: None,
            found: (0, 0),
            md_cache: CommonMarkCache::default(),
            job: None,
            rendered: None,
            title: String::new(),
            theme: egui::ThemePreference::System,
            incoming,
        };
        if let Some(s) = cc.storage {
            app.mode = match s.get_string("mode").as_deref() {
                Some("read") => Mode::Read,
                Some("edit") => Mode::Edit,
                _ => Mode::Split,
            };
            cc.egui_ctx.set_theme(match s.get_string("theme").as_deref() {
                Some("dark") => egui::ThemePreference::Dark,
                Some("light") => egui::ThemePreference::Light,
                _ => egui::ThemePreference::System,
            });
            app.sidebar = s.get_string("sidebar").as_deref() != Some("0");
            // "folder" adalah kunci versi lama yang hanya menyimpan satu folder.
            let folders = s.get_string("folders").or_else(|| s.get_string("folder"));
            for root in folders.unwrap_or_default().lines().map(PathBuf::from) {
                if root.is_dir() {
                    app.tree.add(root);
                }
            }
        }
        // Buka lagi tab yang belum ditutup pengguna. File yang sudah hilang dilewati.
        if let Some(s) = cc.storage {
            app.restore(
                &s.get_string("session").unwrap_or_default(),
                s.get_string("active").as_deref(),
            );
        }
        let opened_file = args.iter().any(|p| p.is_file());
        for p in args {
            app.open_path(p);
        }
        if opened_file {
            app.mode = Mode::Read; // klik dua kali file: langsung mode baca
        }
        app
    }

    // ---------- Sesi ----------

    fn session(&self) -> (String, String) {
        let paths: Vec<_> = self
            .docs
            .iter()
            .filter_map(|d| d.path.as_deref().map(Path::to_string_lossy))
            .collect();
        let active = self.docs.get(self.active).and_then(|d| d.path.as_deref());
        (paths.join("\n"), active.map_or_else(String::new, |p| p.to_string_lossy().into_owned()))
    }

    fn restore(&mut self, session: &str, active: Option<&str>) {
        for path in session.lines().map(PathBuf::from).filter(|p| p.is_file()) {
            match Document::load(self.next_id, path) {
                Ok(doc) => self.push(doc),
                Err(_) => continue,
            }
        }
        let active = active.map(Path::new);
        if let Some(i) = self.docs.iter().position(|d| d.path.as_deref() == active) {
            self.active = i;
        }
    }

    // ---------- File ----------

    fn open_path(&mut self, path: PathBuf) {
        let path = std::path::absolute(&path).unwrap_or(path);
        if path.is_dir() {
            self.tree.add(path);
            self.sidebar = true;
            return;
        }
        if let Some(i) = self.docs.iter().position(|d| d.path.as_ref() == Some(&path)) {
            self.active = i;
            return;
        }
        match Document::load(self.next_id, path) {
            Ok(doc) => self.push(doc),
            Err(e) => self.dialog = Some(Dialog::Error(e)),
        }
    }

    fn kind(&self) -> Kind {
        viewer::kind_of(self.docs.get(self.active).and_then(|d| d.path.as_deref()))
    }

    /// Pratinjau Markdown/HTML menata seluruh isi, jadi dimatikan untuk file besar.
    fn previewable(&self) -> bool {
        let large = self.docs.get(self.active).is_some_and(Document::read_only);
        match self.kind() {
            Kind::Plain => false,
            Kind::Markdown | Kind::Html => !large,
            _ => true,
        }
    }

    /// File tanpa pratinjau selalu tampil sebagai editor.
    fn view_mode(&self) -> Mode {
        if self.previewable() { self.mode } else { Mode::Edit }
    }

    fn push(&mut self, doc: Document) {
        self.next_id += 1;
        self.docs.push(doc);
        self.active = self.docs.len() - 1;
    }

    fn new_doc(&mut self) {
        self.push(Document::untitled(self.next_id));
        if self.mode == Mode::Read {
            self.mode = Mode::Split;
        }
    }

    fn pick_files(&mut self) {
        let files = rfd::FileDialog::new().pick_files();
        for p in files.unwrap_or_default() {
            self.open_path(p);
        }
    }

    fn pick_folder(&mut self) {
        // Bisa memilih beberapa folder sekaligus.
        for p in rfd::FileDialog::new().pick_folders().unwrap_or_default() {
            self.open_path(p);
        }
    }

    /// true jika tersimpan.
    fn save(&mut self, i: usize, save_as: bool, force: bool) -> bool {
        let Some(doc) = self.docs.get_mut(i) else {
            return false;
        };
        let target = match (&doc.path, save_as) {
            (Some(p), false) => p.clone(),
            _ => {
                let mut dialog = rfd::FileDialog::new()
                    .set_file_name(format!("{}{}", doc.name(), if doc.path.is_none() { ".md" } else { "" }));
                if let Some(dir) = self.tree.root_for(doc.path.as_deref()) {
                    dialog = dialog.set_directory(dir);
                }
                match dialog.save_file() {
                    Some(p) => p,
                    None => return false,
                }
            }
        };
        match doc.save(target, force || save_as) {
            Ok(()) => {
                self.tree.refresh();
                true
            }
            Err(SaveError::Changed) => {
                self.dialog = Some(Dialog::Changed(doc.id));
                false
            }
            Err(SaveError::Other(e)) => {
                self.dialog = Some(Dialog::Error(e));
                false
            }
        }
    }

    fn close(&mut self, ctx: &egui::Context, i: usize) {
        if i >= self.docs.len() {
            return;
        }
        self.docs.remove(i);
        if self.active > i || self.active >= self.docs.len() {
            self.active = self.active.saturating_sub(1);
        }
        // Lepaskan gambar dan cache dari memori.
        ctx.forget_all_images();
        self.md_cache = CommonMarkCache::default();
        self.job = None;
        self.rendered = None;
        self.lines = None;
    }

    fn request_close(&mut self, ctx: &egui::Context, i: usize) {
        match self.docs.get(i) {
            Some(d) if d.dirty() => {
                self.active = i;
                self.dialog = Some(Dialog::CloseTab(d.id));
            }
            _ => self.close(ctx, i),
        }
    }

    // ---------- Pengeditan ----------

    fn editor_id(&self) -> Option<egui::Id> {
        self.docs.get(self.active).map(|d| egui::Id::unique(("editor", d.id)))
    }

    fn selection(&self, ctx: &egui::Context) -> (usize, usize) {
        let range = self
            .editor_id()
            .and_then(|id| TextEditState::load(ctx, id))
            .and_then(|s| s.cursor.char_range());
        range.map_or((0, 0), |r| {
            let (a, b) = (r.primary.index.0, r.secondary.index.0);
            (a.min(b), a.max(b))
        })
    }

    fn select(&mut self, ctx: &egui::Context, a: usize, b: usize) {
        if let Some(id) = self.editor_id() {
            let mut state = TextEditState::load(ctx, id).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(CCursorRange::two(CCursor::new(CharIndex(a)), CCursor::new(CharIndex(b)))));
            state.store(ctx, id);
            ctx.memory_mut(|m| m.request_focus(id));
            self.scroll_to_cursor = true;
        }
    }

    fn wrap(&mut self, ctx: &egui::Context, mark: &str) {
        let (a, b) = self.selection(ctx);
        let Some(doc) = self.docs.get_mut(self.active) else {
            return;
        };
        let (from, to) = (byte_at(&doc.text, a), byte_at(&doc.text, b));
        doc.text.insert_str(to, mark);
        doc.text.insert_str(from, mark);
        let n = mark.chars().count();
        self.select(ctx, a + n, b + n);
    }

    fn find_next(&mut self, ctx: &egui::Context) {
        let (_, end) = self.selection(ctx);
        let Some(doc) = self.docs.get(self.active) else {
            return;
        };
        let q = &self.find.query;
        if q.is_empty() {
            return;
        }
        if doc.read_only() {
            let start = if self.found.0 == doc.id { self.found.1 } else { 0 };
            let found = doc.text.get(start..).and_then(|t| t.find(q)).map(|i| i + start).or_else(|| doc.text.find(q));
            if let Some(i) = found {
                self.found = (doc.id, i + q.len());
                self.jump_line = Some(doc.text[..i].matches('\n').count());
            }
            return;
        }
        let from = byte_at(&doc.text, end);
        let found = doc.text[from..].find(q).map(|i| i + from).or_else(|| doc.text.find(q));
        if let Some(i) = found {
            let a = doc.text[..i].chars().count();
            let b = a + q.chars().count();
            if self.view_mode() == Mode::Read {
                self.mode = Mode::Split;
            }
            self.select(ctx, a, b);
        }
    }

    fn replace_one(&mut self, ctx: &egui::Context) {
        let (a, b) = self.selection(ctx);
        if let Some(doc) = self.docs.get_mut(self.active).filter(|d| !d.read_only()) {
            let (from, to) = (byte_at(&doc.text, a), byte_at(&doc.text, b));
            if from < to && doc.text[from..to] == self.find.query {
                doc.text.replace_range(from..to, &self.find.replace);
                let end = a + self.find.replace.chars().count();
                self.select(ctx, end, end);
            }
        }
        self.find_next(ctx);
    }

    // ---------- Pintasan ----------

    fn shortcuts(&mut self, ctx: &egui::Context) {
        if self.dialog.is_some() {
            return;
        }
        let key = |mods: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(mods, k));
        let cmd = Modifiers::COMMAND;
        let shift = Modifiers::COMMAND | Modifiers::SHIFT;
        // Yang memakai Shift diperiksa lebih dulu.
        if key(shift, Key::O) {
            self.pick_folder();
        } else if key(cmd, Key::O) {
            self.pick_files();
        }
        if key(shift, Key::S) {
            self.save(self.active, true, false);
        } else if key(cmd, Key::S) {
            self.save(self.active, false, false);
        }
        if key(shift, Key::E) {
            self.sidebar = !self.sidebar;
        }
        if key(cmd, Key::N) {
            self.new_doc();
        }
        if key(cmd, Key::W) {
            self.request_close(ctx, self.active);
        }
        let n = self.docs.len();
        if n > 0 {
            if key(shift, Key::Tab) {
                self.active = (self.active + n - 1) % n;
            } else if key(cmd, Key::Tab) {
                self.active = (self.active + 1) % n;
            }
        }
        for (k, m) in [(Key::Num1, Mode::Read), (Key::Num2, Mode::Split), (Key::Num3, Mode::Edit)] {
            if key(cmd, k) {
                self.mode = m;
            }
        }
        if key(cmd, Key::F) {
            self.find.open = true;
            self.find.focus = true;
        }
        if self.find.open && key(Modifiers::NONE, Key::Escape) {
            self.find.open = false;
        }
        if self.kind() == Kind::Markdown && self.editor_id().is_some_and(|id| ctx.memory(|m| m.has_focus(id))) {
            if key(cmd, Key::B) {
                self.wrap(ctx, "**");
            }
            if key(cmd, Key::I) {
                self.wrap(ctx, "_");
            }
        }
    }

    // ---------- Tampilan ----------

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        // Di jendela sempit cukup ikon; namanya muncul saat disorot.
        let compact = ui.available_width() < 900.0;
        let dirty = self.docs.get(self.active).is_some_and(Document::dirty);
        let has_doc = !self.docs.is_empty();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.spacing_mut().button_padding = egui::vec2(10.0, 5.0);
            ui.spacing_mut().interact_size.y = 30.0;

            if tool_button(ui, "➕", "Baru", "Ctrl+N", compact, false).clicked() {
                self.new_doc();
            }
            if tool_button(ui, "📄", "Buka", "Buka file (Ctrl+O)", compact, false).clicked() {
                self.pick_files();
            }
            if tool_button(ui, "📂", "Folder", "Tambah folder (Ctrl+Shift+O)", compact, false).clicked() {
                self.pick_folder();
            }
            ui.add_enabled_ui(has_doc, |ui| {
                let tip = "Simpan (Ctrl+S), Simpan sebagai (Ctrl+Shift+S)";
                if tool_button(ui, "💾", "Simpan", tip, compact, dirty).clicked() {
                    self.save(self.active, false, false);
                }
            });
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);
            if tool_button(ui, "🗀", "Explorer", "Tampilkan Explorer (Ctrl+Shift+E)", compact, self.sidebar).clicked() {
                self.sidebar = !self.sidebar;
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let dark = ui.visuals().dark_mode;
                let (icon, tip) = if dark { ("☀", "Tema terang") } else { ("🌙", "Tema gelap") };
                if tool_button(ui, icon, "", tip, true, false).clicked() {
                    ui.ctx().set_theme(if dark { egui::Theme::Light } else { egui::Theme::Dark });
                }
                ui.add_space(8.0);
                let previewable = !has_doc || self.previewable();
                ui.add_enabled_ui(previewable, |ui| self.mode_switch(ui, compact))
                    .response
                    .on_disabled_hover_text("Format ini tidak punya pratinjau");
                if self.kind() == Kind::Html {
                    ui.add_space(8.0);
                    self.browser_button(ui, compact);
                }
            });
        });
    }

    /// Pratinjau HTML di aplikasi disederhanakan; tampilan penuh ada di peramban.
    fn browser_button(&mut self, ui: &mut egui::Ui, compact: bool) {
        let path = self.docs.get(self.active).and_then(|d| d.path.clone());
        let tip = "Buka versi tersimpan di peramban. Skrip di halaman itu akan dijalankan.";
        if tool_button(ui, "🌐", "Buka di browser", tip, compact, false).clicked() {
            if let Some(p) = path {
                if let Err(e) = open::that_detached(p) {
                    self.dialog = Some(Dialog::Error(e.to_string()));
                }
            }
        }
    }

    /// Tiga mode dalam satu bingkai. Dipanggil dari tata letak kanan-ke-kiri.
    fn mode_switch(&mut self, ui: &mut egui::Ui, compact: bool) {
        let has_doc = !self.docs.is_empty();
        egui::Frame::NONE
            .fill(ui.visuals().extreme_bg_color)
            .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
            .corner_radius(9.0)
            .inner_margin(2.0)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.spacing_mut().interact_size.y = 26.0;
                for (mode, icon, name, tip) in [
                    (Mode::Edit, "✏", "Edit", "Ctrl+3"),
                    (Mode::Split, "📑", "Berdampingan", "Ctrl+2"),
                    (Mode::Read, "📖", "Baca", "Ctrl+1"),
                ] {
                    let active = if has_doc { self.view_mode() } else { self.mode };
                    if tool_button(ui, icon, name, tip, compact, active == mode).clicked() {
                        self.mode = mode;
                    }
                }
            });
    }

    fn tabs(&mut self, ui: &mut egui::Ui) {
        let mut close = None;
        egui::ScrollArea::horizontal().id_salt("tabs").show(ui, |ui| {
            ui.horizontal(|ui| {
                for (i, d) in self.docs.iter().enumerate() {
                    let mark = if d.dirty() { "• " } else { "" };
                    let mut tab = ui.selectable_label(i == self.active, format!("{mark}{}", d.name()));
                    if let Some(p) = &d.path {
                        tab = tab.on_hover_text(p.to_string_lossy());
                    }
                    if tab.clicked() {
                        self.active = i;
                    }
                    if tab.middle_clicked() || ui.small_button("×").on_hover_text("Tutup (Ctrl+W)").clicked() {
                        close = Some(i);
                    }
                    ui.separator();
                }
            });
        });
        if let Some(i) = close {
            self.request_close(ui.ctx(), i);
        }
    }

    fn explorer(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("+ Folder").on_hover_text("Ctrl+Shift+O").clicked() {
                self.pick_folder();
            }
            if ui.button("Muat ulang").clicked() {
                self.tree.refresh();
            }
        });
        ui.separator();
        if self.tree.roots.is_empty() {
            ui.label("Belum ada folder.");
            return;
        }
        let active = self.docs.get(self.active).and_then(|d| d.path.clone());
        let action = egui::ScrollArea::both()
            .id_salt("tree")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                self.tree.show(ui, active.as_deref())
            })
            .inner;
        match action {
            Some(Action::Open(p)) => self.open_path(p),
            Some(Action::Remove(p)) => self.tree.remove(&p),
            None => {}
        }
    }

    fn find_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Cari");
            let q = ui.add(egui::TextEdit::singleline(&mut self.find.query).desired_width(180.0));
            if std::mem::take(&mut self.find.focus) {
                q.request_focus();
            }
            // Enter harus "dimakan" di sini, kalau tidak editor menimpanya ke kata yang terpilih.
            let enter = q.lost_focus() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
            if ui.button("Berikutnya").clicked() || enter {
                self.find_next(ui.ctx());
            }
            ui.label("Ganti");
            ui.add(egui::TextEdit::singleline(&mut self.find.replace).desired_width(180.0));
            if ui.button("Ganti").clicked() {
                self.replace_one(ui.ctx());
            }
            if ui.button("Semua").clicked() && !self.find.query.is_empty() {
                if let Some(d) = self.docs.get_mut(self.active).filter(|d| !d.read_only()) {
                    d.text = d.text.replace(&self.find.query, &self.find.replace);
                }
            }
            if ui.button("×").clicked() {
                self.find.open = false;
            }
        });
    }

    /// Tampilan hemat RAM untuk file besar: hanya baris yang terlihat yang ditata.
    fn large_view(&mut self, ui: &mut egui::Ui) {
        let Some(doc) = self.docs.get_mut(self.active) else {
            return;
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(format!(
                "File besar ({:.1} MB), dibuka baca-saja agar hemat RAM.",
                doc.text.len() as f32 / 1_048_576.0
            ));
            let hint = "Bisa memakai ratusan MB RAM dan terasa lambat";
            if ui.button("Tetap edit").on_hover_text(hint).clicked() {
                doc.force_edit = true;
            }
        });
        ui.separator();
        if self.lines.as_ref().is_none_or(|(id, _)| *id != doc.id) {
            let starts = std::iter::once(0)
                .chain(doc.text.match_indices('\n').map(|(i, _)| i + 1))
                .collect();
            self.lines = Some((doc.id, starts));
        }
        let Some((_, starts)) = &self.lines else {
            return;
        };
        let height = ui.fonts_mut(|f| f.row_height(&egui::FontId::monospace(FONT_SIZE)));
        let mut area = egui::ScrollArea::both()
            .id_salt(("large", doc.id))
            .auto_shrink([false, false]);
        if let Some(line) = self.jump_line.take() {
            let step = height + ui.spacing().item_spacing.y;
            area = area.vertical_scroll_offset(line.saturating_sub(5) as f32 * step);
        }
        area.show_rows(ui, height, starts.len(), |ui, range| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            for i in range {
                let end = starts.get(i + 1).map_or(doc.text.len(), |n| n - 1);
                // Baris yang sangat panjang (mis. JSON diperkecil) dipotong.
                let line: String = doc.text[starts[i]..end].chars().take(2000).collect();
                ui.horizontal(|ui| {
                    ui.weak(egui::RichText::new(format!("{:>7}", i + 1)).monospace());
                    ui.label(egui::RichText::new(line).monospace().size(FONT_SIZE));
                });
            }
        });
    }

    fn editor(&mut self, ui: &mut egui::Ui) {
        if self.docs.get(self.active).is_some_and(Document::read_only) {
            return self.large_view(ui);
        }
        let dark = ui.visuals().dark_mode;
        let Some(doc) = self.docs.get_mut(self.active) else {
            return;
        };
        let id = egui::Id::unique(("editor", doc.id));
        // Nama seperti "Makefile" atau ".env" tidak punya ekstensi.
        let ext = doc.path.as_deref().map_or_else(String::new, |p| {
            p.extension()
                .or_else(|| p.file_name())
                .map_or_else(String::new, |e| e.to_string_lossy().trim_start_matches('.').to_ascii_lowercase())
        });
        let cache = &mut self.job;
        let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, width: f32| {
            let key = hash_of((text.as_str(), &ext, dark));
            if cache.as_ref().is_none_or(|(k, _)| *k != key) {
                *cache = Some((key, highlight::job(text.as_str(), &ext, dark, FONT_SIZE)));
            }
            let mut job = cache.as_ref().map(|(_, j)| j.clone()).unwrap_or_default();
            job.wrap.max_width = width;
            ui.fonts_mut(|f| f.layout_job(job))
        };
        let scroll = std::mem::take(&mut self.scroll_to_cursor);
        egui::ScrollArea::vertical()
            .id_salt(("editor-scroll", doc.id))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    let gutter = 44.0;
                    let (left, _) = ui.allocate_exact_size(egui::vec2(gutter, 0.0), egui::Sense::hover());
                    let out = egui::TextEdit::multiline(&mut doc.text)
                        .id(id)
                        .font(egui::FontId::monospace(FONT_SIZE))
                        .frame(egui::Frame::NONE)
                        .lock_focus(true)
                        .desired_width(f32::INFINITY)
                        .desired_rows(30)
                        .layouter(&mut layouter)
                        .show(ui);
                    // Nomor baris, hanya yang terlihat.
                    let mut line = 1;
                    let mut start = true;
                    for row in &out.galley.rows {
                        let y = out.galley_pos.y + row.pos.y;
                        if start && ui.clip_rect().y_range().contains(y) {
                            ui.painter().text(
                                egui::pos2(left.left() + gutter - 10.0, y),
                                egui::Align2::RIGHT_TOP,
                                line,
                                egui::FontId::monospace(FONT_SIZE - 2.0),
                                ui.visuals().weak_text_color(),
                            );
                        }
                        start = row.ends_with_newline;
                        if start {
                            line += 1;
                        }
                    }
                    if scroll {
                        if let Some(r) = out.cursor_range {
                            let rect = out.galley.pos_from_cursor(r.primary);
                            ui.scroll_to_rect(rect.translate(out.galley_pos.to_vec2()), Some(egui::Align::Center));
                        }
                        ui.ctx().request_repaint();
                    }
                });
            });
    }

    fn preview(&mut self, ui: &mut egui::Ui) {
        let kind = self.kind();
        let Some(doc) = self.docs.get(self.active) else {
            return;
        };
        let dir = doc.path.as_deref().and_then(Path::parent);
        let key = hash_of((&doc.text, &doc.path));
        if self.rendered.as_ref().is_none_or(|(k, _)| *k != key) {
            self.rendered = Some((key, viewer::render(ui.ctx(), kind, &doc.text, dir)));
        }
        let Some((_, rendered)) = &self.rendered else {
            return;
        };
        let cache = &mut self.md_cache;
        ui.push_id(("preview", doc.id), |ui| match rendered {
            Rendered::Markdown(text) => {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    egui::Frame::NONE.inner_margin(12.0).show(ui, |ui| {
                        let width = ui.available_width().min(820.0);
                        ui.set_max_width(width);
                        CommonMarkViewer::new()
                            .max_image_width(Some(width as usize))
                            .show(ui, cache, text);
                    });
                });
            }
            other => viewer::show(ui, other),
        });
        self.follow_links(ui.ctx());
    }

    /// Tautan web dibuka di peramban, tautan ke file lokal dibuka sebagai tab.
    fn follow_links(&mut self, ctx: &egui::Context) {
        let mut urls = Vec::new();
        ctx.output_mut(|o| {
            o.commands.retain(|c| match c {
                egui::OutputCommand::OpenUrl(u) => {
                    urls.push(u.url.clone());
                    false
                }
                _ => true,
            });
        });
        for url in urls {
            let lower = url.to_ascii_lowercase();
            if ["http://", "https://", "mailto:"].iter().any(|p| lower.starts_with(p)) {
                if let Err(e) = open::that_detached(&url) {
                    self.dialog = Some(Dialog::Error(e.to_string()));
                }
                continue;
            }
            let rel = preview::percent_decode(url.split(['#', '?']).next().unwrap_or(""));
            let dir = self.docs.get(self.active).and_then(|d| d.path.as_deref()?.parent());
            if let Some(p) = dir.and_then(|d| join_relative(d, &rel)) {
                // Hanya dibuka sebagai teks di editor, tidak pernah dijalankan.
                if p.is_file() {
                    self.open_path(p);
                }
            }
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        let (text, buttons): (String, &[&str]) = match &dialog {
            Dialog::CloseTab(_) => ("Ada perubahan yang belum disimpan.".into(), &["Simpan", "Buang", "Batal"]),
            Dialog::Changed(_) => ("File ini sudah diubah program lain.".into(), &["Timpa", "Muat ulang", "Batal"]),
            Dialog::Quit => ("Masih ada file yang belum disimpan.".into(), &["Simpan semua", "Buang", "Batal"]),
            Dialog::Error(e) => (e.clone(), &["OK"]),
        };
        // Ketikan tidak boleh tembus ke editor di belakang dialog.
        if let Some(id) = self.editor_id() {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
        let mut choice = None;
        let modal = egui::Modal::new(egui::Id::unique("dialog")).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.label(text);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                for (i, b) in buttons.iter().enumerate() {
                    if ui.button(*b).clicked() {
                        choice = Some(i);
                    }
                }
            });
        });
        let cancel = buttons.len() - 1;
        if choice.is_none() && modal.should_close() {
            choice = Some(cancel);
        }
        let Some(choice) = choice else {
            self.dialog = Some(dialog);
            return;
        };
        let find = |docs: &[Document], id: u64| docs.iter().position(|d| d.id == id);
        match dialog {
            Dialog::CloseTab(id) => {
                if let Some(i) = find(&self.docs, id) {
                    if choice == 1 || (choice == 0 && self.save(i, false, false)) {
                        self.close(ctx, i);
                    }
                }
            }
            Dialog::Changed(id) => {
                if let Some(i) = find(&self.docs, id) {
                    if choice == 0 {
                        self.save(i, false, true);
                    } else if choice == 1 {
                        if let Some(p) = self.docs[i].path.clone() {
                            match Document::load(id, p) {
                                Ok(d) => self.docs[i] = d,
                                Err(e) => self.dialog = Some(Dialog::Error(e)),
                            }
                        }
                    }
                }
            }
            Dialog::Quit => {
                let ok = match choice {
                    0 => (0..self.docs.len()).all(|i| {
                        if !self.docs[i].dirty() {
                            return true;
                        }
                        self.active = i;
                        self.save(i, false, false)
                    }),
                    1 => true,
                    _ => false,
                };
                if ok {
                    self.quitting = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Dialog::Error(_) => {}
        }
    }
}

/// Tombol toolbar: ikon dan nama, tanpa bingkai, berwarna penuh bila aktif.
fn tool_button(
    ui: &mut egui::Ui,
    icon: &str,
    name: &str,
    tip: &str,
    compact: bool,
    active: bool,
) -> egui::Response {
    let text = if compact { icon.to_owned() } else { format!("{icon}  {name}") };
    let text = egui::RichText::new(text);
    let button = if active {
        egui::Button::new(text.color(egui::Color32::WHITE)).fill(egui::Color32::from_rgb(31, 111, 196))
    } else {
        egui::Button::new(text).frame_when_inactive(false)
    }
    .corner_radius(7.0);
    ui.add(button.min_size(egui::vec2(32.0, 0.0))).on_hover_text(tip)
}

fn byte_at(text: &str, chars: usize) -> usize {
    text.char_indices().nth(chars).map_or(text.len(), |(i, _)| i)
}

impl eframe::App for App {
    /// Dipanggil juga saat jendela diminimalkan.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(paths) = self.incoming.try_recv() {
            for p in paths {
                self.open_path(p);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting && self.docs.iter().any(Document::dirty) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.dialog = Some(Dialog::Quit);
        }

        // Seret-lepas file atau folder.
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        for p in dropped {
            self.open_path(p);
        }

        self.shortcuts(&ctx);

        let bar = egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin::symmetric(10, 7));
        egui::Panel::top("toolbar").frame(bar).show(ui, |ui| self.toolbar(ui));
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| match self.docs.get(self.active) {
                Some(d) => {
                    ui.small(format!(
                        "{} kata, {} baris, {}, {}",
                        d.text.split_whitespace().count(),
                        d.text.split('\n').count(),
                        if d.crlf { "CRLF" } else { "LF" },
                        d.encoding.label(),
                    ));
                }
                None => {
                    ui.small("Siap");
                }
            });
        });
        if self.sidebar {
            egui::Panel::left("explorer")
                .resizable(true)
                .default_size(230.0)
                .show(ui, |ui| self.explorer(ui));
        }
        if !self.docs.is_empty() {
            egui::Panel::top("tabbar").show(ui, |ui| self.tabs(ui));
            if self.find.open {
                egui::Panel::top("find").show(ui, |ui| self.find_bar(ui));
            }
        }
        if self.view_mode() == Mode::Split && !self.docs.is_empty() {
            let width = ui.available_width();
            let half = width / 2.0;
            egui::Panel::right("split")
                .resizable(true)
                .default_size(half)
                // Sisakan ruang untuk editor saat jendela diperkecil.
                .max_size((width - 240.0).max(160.0))
                .show(ui, |ui| self.preview(ui));
        }
        egui::CentralPanel::default().show(ui, |ui| {
            if self.docs.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.weak("Buka file (Ctrl+O), tambah folder (Ctrl+Shift+O), atau seret ke sini.");
                });
            } else if self.view_mode() == Mode::Read {
                self.preview(ui);
            } else {
                self.editor(ui);
            }
        });

        self.dialogs(&ctx);
        self.theme = ctx.options(|o| o.theme_preference);

        let title = match self.docs.get(self.active) {
            Some(d) => format!("{}{} - Simple Editor Markdown", if d.dirty() { "• " } else { "" }, d.name()),
            None => "Simple Editor Markdown".into(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let mode = match self.mode {
            Mode::Read => "read",
            Mode::Split => "split",
            Mode::Edit => "edit",
        };
        storage.set_string("mode", mode.into());
        let (session, active) = self.session();
        storage.set_string("session", session);
        storage.set_string("active", active);
        let theme = match self.theme {
            egui::ThemePreference::Dark => "dark",
            egui::ThemePreference::Light => "light",
            egui::ThemePreference::System => "system",
        };
        storage.set_string("theme", theme.into());
        storage.set_string("sidebar", if self.sidebar { "1" } else { "0" }.into());
        let folders: Vec<_> = self.tree.roots.iter().map(|r| r.to_string_lossy()).collect();
        storage.set_string("folders", folders.join("\n"));
    }

    fn persist_egui_memory(&self) -> bool {
        false
    }
}
