//! Menyiapkan Markdown sebelum ditampilkan.

use std::path::Path;

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

use crate::doc::join_relative;

pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            if let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Front matter dijadikan blok kode, dan gambar dibatasi ke file relatif lokal.
/// Gambar internet diganti tautan, sehingga aplikasi tidak pernah mengunduh apa pun.
pub fn prepare(source: &str, dir: Option<&Path>) -> String {
    let mut body = source.to_owned();
    if let Some(rest) = source.strip_prefix("---\n") {
        if let Some(end) = rest.find("\n---\n") {
            body = format!("```yaml\n{}\n```\n{}", &rest[..end], &rest[end + 5..]);
        }
    }

    let mut edits = Vec::new();
    let mut current: Option<(std::ops::Range<usize>, String, String)> = None;
    let options = Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH;
    for (event, range) in Parser::new_ext(&body, options).into_offset_iter() {
        match event {
            Event::Start(Tag::Image { dest_url, .. }) if current.is_none() => {
                current = Some((range, dest_url.into_string(), String::new()));
            }
            Event::Text(t) | Event::Code(t) => {
                if let Some((_, _, alt)) = current.as_mut() {
                    alt.push_str(&t);
                }
            }
            Event::End(TagEnd::Image) => {
                if let Some((range, url, alt)) = current.take() {
                    edits.push((range, image(&url, &alt, dir)));
                }
            }
            _ => {}
        }
    }
    for (range, replacement) in edits.into_iter().rev() {
        body.replace_range(range, &replacement);
    }
    body
}

fn image(url: &str, alt: &str, dir: Option<&Path>) -> String {
    let alt = alt.replace(['[', ']', '\n'], " ");
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return format!("[gambar: {alt}](<{}>)", url.replace(['<', '>'], ""));
    }
    let local = dir.and_then(|d| join_relative(d, &percent_decode(url)));
    match local {
        Some(p) if p.is_file() => {
            let p = p.to_string_lossy().replace('\\', "/");
            format!("![{alt}](<file://{p}>)")
        }
        _ => format!("*(gambar tidak tersedia: {alt})*"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gambar_dibatasi() {
        let dir = std::env::temp_dir();
        std::fs::write(dir.join("smd a.png"), "x").unwrap();
        let out = prepare("![a](smd%20a.png)", Some(&dir));
        assert!(out.starts_with("![a](<file://") && out.contains("smd a.png"), "{out}");
        for bad in ["![b](//srv/x.png)", "![b](file:////srv/x.png)", "![b](<\\\\\\\\srv\\\\x.png>)", "![b][r]\n\n[r]: /etc/passwd"] {
            let out = prepare(bad, Some(&dir));
            assert!(out.starts_with("*(gambar tidak tersedia"), "{bad} -> {out}");
        }
        assert!(prepare("![c](https://x.test/i.png)", None).starts_with("[gambar: c]"));
    }

    #[test]
    fn front_matter_jadi_kode() {
        assert!(prepare("---\na: 1\n---\nisi", None).starts_with("```yaml\na: 1\n```\nisi"));
    }
}
