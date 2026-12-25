//! Satu dokumen yang terbuka di satu tab.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::SystemTime,
};

pub const TEXT_EXT: &[&str] = &["md", "markdown", "mdx", "txt"];
const MAX_TEXT: u64 = 10 * 1024 * 1024;

pub fn is_text_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| TEXT_EXT.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Gabungkan path relatif dari dalam dokumen. Path absolut, drive, URL, dan
/// UNC (\\server\...) ditolak supaya dokumen asing tidak bisa memancing akses jaringan.
pub fn join_relative(dir: &Path, rel: &str) -> Option<PathBuf> {
    if rel.is_empty() || rel.starts_with(['/', '\\']) || rel.contains(':') {
        return None;
    }
    Some(dir.join(rel))
}

#[derive(Debug)]
pub enum SaveError {
    /// File di disk sudah diubah program lain.
    Changed,
    Other(String),
}

pub struct Document {
    pub id: u64,
    pub path: Option<PathBuf>,
    /// Selalu memakai "\n"; bentuk asli dikembalikan saat menyimpan.
    pub text: String,
    saved: String,
    mtime: Option<SystemTime>,
    pub crlf: bool,
    bom: bool,
}

fn mtime_of(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok()?.modified().ok()
}

impl Document {
    pub fn untitled(id: u64) -> Self {
        Self {
            id,
            path: None,
            text: String::new(),
            saved: String::new(),
            mtime: None,
            crlf: cfg!(windows),
            bom: false,
        }
    }

    pub fn load(id: u64, path: PathBuf) -> Result<Self, String> {
        if !is_text_file(&path) {
            return Err("Hanya file .md, .markdown, .mdx, atau .txt".into());
        }
        let meta = fs::metadata(&path).map_err(|e| format!("Tidak bisa membuka file: {e}"))?;
        if meta.len() > MAX_TEXT {
            return Err("File lebih besar dari 10 MB".into());
        }
        let mtime = mtime_of(&path);
        let bytes = fs::read(&path).map_err(|e| format!("Tidak bisa membaca file: {e}"))?;
        let raw = String::from_utf8(bytes)
            .map_err(|_| "File bukan teks UTF-8, tidak dibuka agar isinya tidak rusak")?;
        let bom = raw.starts_with('\u{feff}');
        let body = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
        let crlf = body.contains("\r\n");
        let text = body.replace("\r\n", "\n").replace('\r', "\n");
        Ok(Self {
            id,
            path: Some(path),
            saved: text.clone(),
            text,
            mtime,
            crlf,
            bom,
        })
    }

    pub fn dirty(&self) -> bool {
        self.text != self.saved
    }

    pub fn name(&self) -> String {
        match self.path.as_ref().and_then(|p| p.file_name()) {
            Some(n) => n.to_string_lossy().into_owned(),
            None => format!("Tanpa judul {}", self.id),
        }
    }

    /// Simpan ke `target`. `force` = abaikan perubahan dari luar.
    pub fn save(&mut self, target: PathBuf, force: bool) -> Result<(), SaveError> {
        if !is_text_file(&target) {
            return Err(SaveError::Other(
                "Nama file harus berakhiran .md, .markdown, .mdx, atau .txt".into(),
            ));
        }
        if !force && self.path.as_ref() == Some(&target) {
            if let (Some(old), Some(now)) = (self.mtime, mtime_of(&target)) {
                if old != now {
                    return Err(SaveError::Changed);
                }
            }
        }
        let mut body = self.text.replace("\r\n", "\n");
        if self.crlf {
            body = body.replace('\n', "\r\n");
        }
        if self.bom {
            body.insert(0, '\u{feff}');
        }
        // Tulis ke file sementara lalu ganti nama, agar file asli tidak terpotong bila gagal.
        let mut tmp = target.clone().into_os_string();
        tmp.push(format!(".{}.tmp", std::process::id()));
        let tmp = PathBuf::from(tmp);
        let result = (|| {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(body.as_bytes())?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp, &target)
        })();
        if let Err(e) = result {
            let _ = fs::remove_file(&tmp);
            return Err(SaveError::Other(format!("Gagal menyimpan: {e}")));
        }
        self.mtime = mtime_of(&target);
        self.saved = self.text.clone();
        self.path = Some(target);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("smd-doc-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn crlf_dan_bom_dipertahankan() {
        let p = temp("a.md");
        fs::write(&p, "\u{feff}satu\r\ndua\r\n").unwrap();
        let mut d = Document::load(1, p.clone()).unwrap();
        assert_eq!(d.text, "satu\ndua\n");
        assert!(!d.dirty());
        d.text.push_str("tiga\n");
        assert!(d.dirty());
        d.save(p.clone(), false).unwrap();
        assert_eq!(fs::read_to_string(p).unwrap(), "\u{feff}satu\r\ndua\r\ntiga\r\n");
        assert!(!d.dirty());
    }

    #[test]
    fn perubahan_luar_terdeteksi() {
        let p = temp("b.md");
        fs::write(&p, "a").unwrap();
        let mut d = Document::load(1, p.clone()).unwrap();
        let f = fs::File::options().write(true).open(&p).unwrap();
        f.set_modified(SystemTime::UNIX_EPOCH).unwrap();
        d.text = "b".into();
        assert!(matches!(d.save(p.clone(), false), Err(SaveError::Changed)));
        assert_eq!(fs::read_to_string(&p).unwrap(), "a");
        d.save(p.clone(), true).unwrap();
        assert_eq!(fs::read_to_string(p).unwrap(), "b");
    }

    #[test]
    fn hanya_teks_dan_path_relatif() {
        assert!(Document::load(1, temp("x.exe")).is_err());
        let dir = temp("");
        assert!(join_relative(&dir, "a/b.png").is_some());
        for bad in ["\\\\srv\\a.png", "//srv/a.png", "/etc/a.png", "C:\\a.png", ""] {
            assert!(join_relative(&dir, bad).is_none(), "{bad}");
        }
    }
}
