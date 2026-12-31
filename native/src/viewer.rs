//! Pratinjau untuk format yang tampilannya berbeda dari isi filenya.

use std::path::Path;

use eframe::egui;
use egui_extras::{Column, TableBuilder};

use crate::preview;

const MAX_ROWS: usize = 50_000;
const MAX_COLUMNS: usize = 60;
/// Sisi terpanjang hasil render SVG, agar memori tetap kecil.
const MAX_SVG: f32 = 1600.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Markdown,
    Html,
    Svg,
    Table(u8),
    Json,
    /// Teks biasa, tidak ada pratinjau.
    Plain,
}

pub fn kind_of(path: Option<&Path>) -> Kind {
    // Dokumen baru dianggap Markdown.
    let Some(path) = path else {
        return Kind::Markdown;
    };
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "md" | "markdown" | "mdx" => Kind::Markdown,
        "html" | "htm" | "xhtml" => Kind::Html,
        "svg" => Kind::Svg,
        "csv" => Kind::Table(b','),
        "tsv" => Kind::Table(b'\t'),
        "json" => Kind::Json,
        _ => Kind::Plain,
    }
}

pub enum Rendered {
    Markdown(String),
    Table(Vec<Vec<String>>),
    Lines(Vec<String>),
    Image(egui::TextureHandle),
    Message(String),
}

pub fn render(ctx: &egui::Context, kind: Kind, text: &str, dir: Option<&Path>) -> Rendered {
    match kind {
        Kind::Markdown => Rendered::Markdown(preview::prepare(text, dir)),
        Kind::Html => match html_to_markdown(text) {
            Ok(md) => Rendered::Markdown(preview::prepare(&md, dir)),
            Err(e) => Rendered::Message(format!("HTML tidak bisa ditampilkan: {e}")),
        },
        Kind::Table(delimiter) => Rendered::Table(table(text, delimiter)),
        Kind::Json => match pretty_json(text) {
            Ok(s) => Rendered::Lines(s.lines().map(str::to_owned).collect()),
            Err(e) => Rendered::Message(format!("JSON tidak valid: {e}")),
        },
        Kind::Svg => match rasterize(text) {
            Ok(image) => Rendered::Image(ctx.load_texture("svg", image, Default::default())),
            Err(e) => Rendered::Message(format!("SVG tidak bisa ditampilkan: {e}")),
        },
        Kind::Plain => Rendered::Message("Format ini tidak punya pratinjau.".into()),
    }
}

fn html_to_markdown(html: &str) -> std::io::Result<String> {
    htmd::HtmlToMarkdown::builder()
        .skip_tags(vec!["head", "script", "style", "noscript", "template"])
        .build()
        .convert(html)
}

fn pretty_json(text: &str) -> serde_json::Result<String> {
    let value: serde_json::Value = serde_json::from_str(text)?;
    serde_json::to_string_pretty(&value)
}

fn table(text: &str, delimiter: u8) -> Vec<Vec<String>> {
    // Excel berbahasa Indonesia sering menyimpan CSV dengan titik koma.
    let first = text.lines().next().unwrap_or("");
    let delimiter = if delimiter == b',' && first.matches(';').count() > first.matches(',').count() {
        b';'
    } else {
        delimiter
    };
    csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter)
        .from_reader(text.as_bytes())
        .records()
        .take(MAX_ROWS)
        .map_while(Result::ok)
        .map(|r| r.iter().take(MAX_COLUMNS).map(str::to_owned).collect())
        .collect()
}

/// Gambar yang dirujuk dari dalam SVG lewat path atau URL tidak pernah dimuat.
fn rasterize(text: &str) -> Result<egui::ColorImage, String> {
    use resvg::{tiny_skia, usvg};

    let mut fonts = usvg::fontdb::Database::new();
    if text.contains("<text") {
        // Font dimuat hanya bila SVG memang berisi tulisan.
        for file in ["segoeui.ttf", "arial.ttf", "consola.ttf"] {
            let _ = fonts.load_font_file(Path::new("C:\\Windows\\Fonts").join(file));
        }
        fonts.set_sans_serif_family("Segoe UI");
    }
    let fonts = usvg::FontdbResolver::new(move || fonts);
    let mut resolvers = usvg::Resolvers {
        font: &fonts,
        ..Default::default()
    };
    resolvers.image_href.resolve_string = Box::new(|_, _, _| None);
    let tree = usvg::Tree::from_str(text, &usvg::Options::default(), &resolvers)
        .map_err(|e| e.to_string())?;
    let size = tree.size();
    let scale = (MAX_SVG / size.width().max(size.height())).min(4.0);
    let width = (size.width() * scale).ceil().max(1.0) as u32;
    let height = (size.height() * scale).ceil().max(1.0) as u32;
    let mut pixmap = tiny_skia::Pixmap::new(width, height).ok_or("ukuran gambar tidak sah")?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    Ok(egui::ColorImage::from_rgba_premultiplied(
        [width as usize, height as usize],
        pixmap.data(),
    ))
}

/// Tabel, baris JSON, gambar, dan pesan. Markdown ditangani oleh pemanggil.
pub fn show(ui: &mut egui::Ui, rendered: &Rendered) {
    match rendered {
        Rendered::Table(rows) => show_table(ui, rows),
        Rendered::Lines(lines) => {
            let height = ui.text_style_height(&egui::TextStyle::Monospace);
            egui::ScrollArea::both().auto_shrink([false, false]).show_rows(
                ui,
                height,
                lines.len(),
                |ui, range| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    for line in &lines[range] {
                        ui.monospace(line);
                    }
                },
            );
        }
        Rendered::Image(texture) => {
            egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                ui.add(egui::Image::new(texture).max_size(ui.available_size()));
            });
        }
        Rendered::Message(text) => {
            ui.add_space(12.0);
            ui.weak(text);
        }
        Rendered::Markdown(_) => {}
    }
}

fn show_table(ui: &mut egui::Ui, rows: &[Vec<String>]) {
    let Some((header, body)) = rows.split_first() else {
        ui.weak("(kosong)");
        return;
    };
    let columns = rows.iter().take(200).map(Vec::len).max().unwrap_or(1).max(1);
    let cell = |ui: &mut egui::Ui, row: &[String], i: usize, strong: bool| {
        let text = row.get(i).map_or("", String::as_str);
        let text = egui::RichText::new(text);
        ui.add(egui::Label::new(if strong { text.strong() } else { text }).truncate())
            .on_hover_text(row.get(i).map_or("", String::as_str));
    };
    egui::ScrollArea::horizontal().show(ui, |ui| {
        TableBuilder::new(ui)
            .striped(true)
            .columns(Column::initial(140.0).at_least(50.0).clip(true).resizable(true), columns)
            .header(24.0, |mut h| {
                for i in 0..columns {
                    h.col(|ui| cell(ui, header, i, true));
                }
            })
            .body(|b| {
                b.rows(22.0, body.len(), |mut r| {
                    let row = &body[r.index()];
                    for i in 0..columns {
                        r.col(|ui| cell(ui, row, i, false));
                    }
                });
            });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jenis_dari_ekstensi() {
        assert_eq!(kind_of(None), Kind::Markdown);
        for (name, kind) in [("a.MD", Kind::Markdown), ("a.htm", Kind::Html), ("a.svg", Kind::Svg), ("a.py", Kind::Plain), ("Makefile", Kind::Plain)] {
            assert_eq!(kind_of(Some(Path::new(name))), kind, "{name}");
        }
    }

    #[test]
    fn html_tanpa_skrip() {
        let md = html_to_markdown("<html><head><title>x</title></head><body><h1>Judul</h1><script>jahat()</script><table><tr><th>a</th></tr><tr><td>1</td></tr></table></body></html>").unwrap();
        assert!(md.contains("# Judul") && md.contains('|'), "{md}");
        assert!(!md.contains("jahat"), "{md}");
    }

    #[test]
    fn tabel_dan_json() {
        assert_eq!(table("a;b\n1;\"x;y\"\n", b',')[1], ["1", "x;y"]);
        assert_eq!(table("a,b\n", b',')[0], ["a", "b"]);
        assert_eq!(pretty_json("{\"b\":12345678901234567890.5,\"a\":1}").unwrap(), "{\n  \"b\": 12345678901234567890.5,\n  \"a\": 1\n}");
        assert!(pretty_json("{").is_err());
    }

    #[test]
    fn svg_dirender_tanpa_memuat_rujukan_luar() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><image href="//server/x.png" width="4" height="4"/></svg>"#;
        let image = rasterize(svg).unwrap();
        assert!(image.pixels().iter().all(|p| p.a() == 0));
        assert!(rasterize("bukan svg").is_err());
    }
}
