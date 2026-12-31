//! Satu dokumen yang terbuka di satu tab.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::SystemTime,
};

const MAX_TEXT: u64 = 10 * 1024 * 1024;
/// Di atas ukuran ini file dibuka baca-saja, karena editor menata seluruh isi
/// sekaligus dan memakai RAM ratusan kali ukuran file.
const LARGE: usize = 256 * 1024;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Encoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
}

impl Encoding {
    pub fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8Bom => "UTF-8 BOM",
            Self::Utf16Le => "UTF-16 LE",
            Self::Utf16Be => "UTF-16 BE",
        }
    }

    /// File biner atau enkode lain ditolak agar isinya tidak rusak saat disimpan.
    fn decode(bytes: Vec<u8>) -> Option<(String, Self)> {
        let utf16 = |rest: &[u8], read: fn([u8; 2]) -> u16| {
            if rest.len() % 2 != 0 {
                return None;
            }
            let units: Vec<u16> = rest.chunks_exact(2).map(|c| read([c[0], c[1]])).collect();
            String::from_utf16(&units).ok()
        };
        let (text, encoding) = match bytes.as_slice() {
            [0xff, 0xfe, rest @ ..] => (utf16(rest, u16::from_le_bytes)?, Self::Utf16Le),
            [0xfe, 0xff, rest @ ..] => (utf16(rest, u16::from_be_bytes)?, Self::Utf16Be),
            [0xef, 0xbb, 0xbf, rest @ ..] => (String::from_utf8(rest.to_vec()).ok()?, Self::Utf8Bom),
            _ => (String::from_utf8(bytes).ok()?, Self::Utf8),
        };
        (!text.contains('\0')).then_some((text, encoding))
    }

    fn encode(self, text: &str) -> Vec<u8> {
        match self {
            Self::Utf8 => text.as_bytes().to_vec(),
            Self::Utf8Bom => [&[0xef, 0xbb, 0xbf], text.as_bytes()].concat(),
            Self::Utf16Le => [0xff, 0xfe]
                .into_iter()
                .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
                .collect(),
            Self::Utf16Be => [0xfe, 0xff]
                .into_iter()
                .chain(text.encode_utf16().flat_map(u16::to_be_bytes))
                .collect(),
        }
    }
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
    pub encoding: Encoding,
    /// Pengguna memilih tetap mengedit file besar.
    pub force_edit: bool,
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
            encoding: Encoding::Utf8,
            force_edit: false,
        }
    }

    pub fn load(id: u64, path: PathBuf) -> Result<Self, String> {
        let meta = fs::metadata(&path).map_err(|e| format!("Tidak bisa membuka file: {e}"))?;
        if meta.len() > MAX_TEXT {
            return Err("File lebih besar dari 10 MB".into());
        }
        let mtime = mtime_of(&path);
        let bytes = fs::read(&path).map_err(|e| format!("Tidak bisa membaca file: {e}"))?;
        let (body, encoding) = Encoding::decode(bytes)
            .ok_or("File biner atau bukan UTF-8/UTF-16, tidak dibuka agar isinya tidak rusak")?;
        let crlf = body.contains("\r\n");
        let text = body.replace("\r\n", "\n").replace('\r', "\n");
        Ok(Self {
            id,
            path: Some(path),
            saved: text.clone(),
            text,
            mtime,
            crlf,
            encoding,
            force_edit: false,
        })
    }

    pub fn read_only(&self) -> bool {
        self.text.len() > LARGE && !self.force_edit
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
        // Tulis ke file sementara lalu ganti nama, agar file asli tidak terpotong bila gagal.
        let mut tmp = target.clone().into_os_string();
        tmp.push(format!(".{}.tmp", std::process::id()));
        let tmp = PathBuf::from(tmp);
        let result = (|| {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(&self.encoding.encode(&body))?;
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
    fn semua_ekstensi_teks_kecuali_biner() {
        for (name, bytes) in [("a.py", &b"print(1)\n"[..]), ("Makefile", b"all:\n"), (".env", b"A=1")] {
            let p = temp(name);
            fs::write(&p, bytes).unwrap();
            let mut d = Document::load(1, p.clone()).unwrap();
            d.save(p.clone(), false).unwrap();
            assert_eq!(fs::read(p).unwrap(), bytes);
        }
        let p = temp("x.exe");
        fs::write(&p, b"MZ\x90\0\x03\0").unwrap();
        assert!(Document::load(1, p).is_err());
    }

    #[test]
    fn file_besar_baca_saja() {
        let p = temp("besar.log");
        fs::write(&p, "x".repeat(LARGE + 1)).unwrap();
        let mut d = Document::load(1, p).unwrap();
        assert!(d.read_only());
        d.force_edit = true;
        assert!(!d.read_only());
    }

    #[test]
    fn utf16_dipertahankan() {
        for bytes in [&b"\xff\xfea\0\r\0\n\0"[..], b"\xfe\xff\0a\0\r\0\n"] {
            let p = temp("u.txt");
            fs::write(&p, bytes).unwrap();
            let mut d = Document::load(1, p.clone()).unwrap();
            assert_eq!(d.text, "a\n");
            d.save(p.clone(), false).unwrap();
            assert_eq!(fs::read(p).unwrap(), bytes);
        }
    }

    #[test]
    fn path_relatif_saja() {
        let dir = temp("");
        assert!(join_relative(&dir, "a/b.png").is_some());
        for bad in ["\\\\srv\\a.png", "//srv/a.png", "/etc/a.png", "C:\\a.png", ""] {
            assert!(join_relative(&dir, bad).is_none(), "{bad}");
        }
    }
}
