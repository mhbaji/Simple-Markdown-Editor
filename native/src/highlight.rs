//! Pewarnaan sintaks sederhana untuk editor.

use eframe::egui::{Color32, FontId, TextFormat, text::LayoutJob};

/// Di atas ukuran ini teks ditampilkan polos agar mengetik tetap lancar.
const MAX_COLORED: usize = 300_000;

pub fn job(text: &str, ext: &str, dark: bool, size: f32) -> LayoutJob {
    let pick = |d: (u8, u8, u8), l: (u8, u8, u8)| {
        let (r, g, b) = if dark { d } else { l };
        Color32::from_rgb(r, g, b)
    };
    let normal = pick((220, 225, 230), (31, 35, 40));
    let heading = pick((121, 192, 255), (11, 87, 164));
    let code = pick((210, 168, 255), (130, 80, 223));
    let muted = pick((139, 148, 158), (110, 119, 129));
    let link = pick((88, 166, 255), (9, 105, 218));

    let mut job = LayoutJob::default();
    let mut add = |s: &str, color: Color32| {
        if !s.is_empty() {
            job.append(s, 0.0, TextFormat::simple(FontId::monospace(size), color));
        }
    };
    if text.len() > MAX_COLORED {
        add(text, normal);
        return job;
    }
    if !matches!(ext, "" | "md" | "markdown" | "mdx") {
        let comment: &[&str] = match ext {
            "rs" | "js" | "jsx" | "ts" | "tsx" | "c" | "h" | "cpp" | "hpp" | "java" | "cs" | "go" | "kt" | "swift" | "dart" | "php" | "ino" | "scss" => &["//"],
            "py" | "sh" | "yaml" | "yml" | "toml" | "ps1" | "rb" | "conf" | "env" | "gitignore" | "dockerfile" => &["#"],
            "ini" => &[";", "#"],
            "sql" | "lua" => &["--"],
            "bat" | "cmd" => &["::", "REM ", "rem "],
            "html" | "htm" | "xml" | "svg" | "xhtml" => &["<!--"],
            _ => &[],
        };
        // Apostrof di Rust adalah lifetime, di teks biasa bagian dari kata.
        let quotes: &[char] = match ext {
            "rs" | "html" | "htm" | "xml" | "svg" | "xhtml" => &['"'],
            "txt" | "log" | "csv" | "tsv" => &[],
            _ => &['"', '\'', '`'],
        };
        for line in text.split_inclusive('\n') {
            let t = line.trim_start();
            if comment.iter().any(|c| t.starts_with(c)) {
                add(line, muted);
                continue;
            }
            let mut rest = line;
            while let Some(i) = rest.find(quotes) {
                let q = rest[i..].chars().next().unwrap_or('"');
                let Some(n) = rest[i + 1..].find(q) else { break };
                let end = i + n + 2;
                add(&rest[..i], normal);
                add(&rest[i..end], code);
                rest = &rest[end..];
            }
            add(rest, normal);
        }
        return job;
    }
    let mut fenced = false;
    for line in text.split_inclusive('\n') {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            fenced = !fenced;
            add(line, muted);
        } else if fenced {
            add(line, code);
        } else if t.starts_with('#') {
            add(line, heading);
        } else if t.starts_with('>') {
            add(line, muted);
        } else {
            // Penanda daftar, lalu kode sebaris dan tautan.
            let indent = line.len() - t.len();
            let marker = ["- ", "* ", "+ "].iter().find(|m| t.starts_with(**m)).map_or(0, |m| m.len());
            add(&line[..indent + marker], muted);
            let mut rest = &line[indent + marker..];
            while let Some(i) = rest.find(['`', '[']) {
                let close = if rest.as_bytes()[i] == b'`' { '`' } else { ')' };
                let Some(n) = rest[i + 1..].find(close) else { break };
                let end = i + n + 2;
                add(&rest[..i], normal);
                add(&rest[i..end], if close == '`' { code } else { link });
                rest = &rest[end..];
            }
            add(rest, normal);
        }
    }
    job
}

#[cfg(test)]
mod tests {
    #[test]
    fn teks_tidak_berubah() {
        for ext in ["md", "py", "rs", "txt", "html", "zzz"] {
            for s in ["# a\n- b `c` [d](e) `\n```\nx\n```\n> q", "é [ ` 😀", "x = 'é' \"y\" '", ""] {
                assert_eq!(super::job(s, ext, true, 14.0).text, s);
            }
        }
    }
}
