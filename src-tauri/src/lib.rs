use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

const MAX_TEXT: u64 = 10 * 1024 * 1024;
const MAX_IMAGE: u64 = 20 * 1024 * 1024;
const TEXT_EXT: &[&str] = &["md", "markdown", "mdx", "txt"];
const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "avif"];

#[derive(serde::Serialize)]
struct Loaded {
    content: String,
    mtime: u64,
}

fn has_ext(path: &Path, list: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| list.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

fn mtime_of(path: &Path) -> Option<u64> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    Some(modified.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64)
}

fn require_text(path: &Path) -> Result<(), String> {
    if has_ext(path, TEXT_EXT) {
        Ok(())
    } else {
        Err("Hanya file .md, .markdown, .mdx, atau .txt".into())
    }
}

/// Gabungkan path relatif dari dalam dokumen. Path absolut, drive, URL, dan
/// UNC (\\server\...) ditolak supaya dokumen asing tidak bisa memancing akses jaringan.
fn join_relative(base: &str, rel: &str) -> Result<PathBuf, String> {
    if rel.is_empty() || rel.starts_with(['/', '\\']) || rel.contains(':') {
        return Err("Path tidak diizinkan".into());
    }
    let dir = Path::new(base).parent().ok_or("Folder dokumen tidak ditemukan")?;
    Ok(dir.join(rel))
}

#[tauri::command]
fn read_file(path: String) -> Result<Loaded, String> {
    let p = Path::new(&path);
    require_text(p)?;
    let meta = fs::metadata(p).map_err(|e| format!("Tidak bisa membuka file: {e}"))?;
    if meta.len() > MAX_TEXT {
        return Err("File lebih besar dari 10 MB".into());
    }
    let mtime = mtime_of(p).unwrap_or(0);
    let bytes = fs::read(p).map_err(|e| format!("Tidak bisa membaca file: {e}"))?;
    let content = String::from_utf8(bytes)
        .map_err(|_| "File bukan teks UTF-8. Tidak dibuka agar isinya tidak rusak.".to_string())?;
    Ok(Loaded { content, mtime })
}

/// `expected` = waktu ubah saat file dibuka. Jika sudah beda, balas "CHANGED".
#[tauri::command]
fn write_file(path: String, content: String, expected: Option<u64>) -> Result<u64, String> {
    let p = Path::new(&path);
    require_text(p)?;
    if let (Some(old), Some(now)) = (expected, mtime_of(p)) {
        if old != now {
            return Err("CHANGED".into());
        }
    }
    // Tulis ke file sementara lalu ganti nama, agar file asli tidak terpotong bila gagal.
    let mut tmp = p.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", std::process::id()));
    let tmp = PathBuf::from(tmp);
    let result = (|| {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, p)
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Gagal menyimpan: {e}"));
    }
    Ok(mtime_of(p).unwrap_or(0))
}

#[tauri::command]
fn read_image(base: String, rel: String) -> Result<tauri::ipc::Response, String> {
    let p = join_relative(&base, &rel)?;
    if !has_ext(&p, IMAGE_EXT) {
        return Err("Bukan file gambar".into());
    }
    if fs::metadata(&p).map_err(|e| e.to_string())?.len() > MAX_IMAGE {
        return Err("Gambar terlalu besar".into());
    }
    fs::read(p).map(tauri::ipc::Response::new).map_err(|e| e.to_string())
}

#[tauri::command]
fn resolve_path(base: String, rel: String) -> Result<String, String> {
    let p = join_relative(&base, &rel)?;
    require_text(&p)?;
    Ok(p.to_string_lossy().into_owned())
}

/// File yang dipakai membuka aplikasi (klik dua kali atau "Buka dengan").
#[tauri::command]
fn startup_file() -> Option<String> {
    let arg = std::env::args_os().nth(1)?;
    let path = std::path::absolute(PathBuf::from(arg)).ok()?;
    (path.is_file() && has_ext(&path, TEXT_EXT)).then(|| path.to_string_lossy().into_owned())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            read_file,
            write_file,
            read_image,
            resolve_path,
            startup_file
        ])
        .run(tauri::generate_context!())
        .expect("gagal menjalankan aplikasi");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> String {
        let dir = std::env::temp_dir().join(format!("sem-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir.join(name).to_string_lossy().into_owned()
    }

    #[test]
    fn simpan_baca_dan_deteksi_perubahan() {
        let p = temp("a.md");
        let t = write_file(p.clone(), "halo\r\n".into(), None).unwrap();
        assert_eq!(read_file(p.clone()).unwrap().content, "halo\r\n");
        assert_eq!(write_file(p.clone(), "x".into(), Some(t + 1)).unwrap_err(), "CHANGED");
        assert_eq!(read_file(p.clone()).unwrap().content, "halo\r\n");
        write_file(p.clone(), "baru".into(), Some(t)).unwrap();
        assert_eq!(read_file(p).unwrap().content, "baru");
    }

    #[test]
    fn tolak_non_teks_dan_non_utf8() {
        assert!(write_file(temp("a.exe"), "x".into(), None).is_err());
        let p = temp("b.md");
        fs::write(&p, [0xff, 0xfe, 0x00]).unwrap();
        assert!(read_file(p).is_err());
    }

    #[test]
    fn path_relatif_saja() {
        let base = temp("doc.md");
        assert!(join_relative(&base, "gambar/a.png").is_ok());
        assert!(join_relative(&base, "../a.png").is_ok());
        for bad in ["\\\\server\\s\\a.png", "//server/a.png", "/etc/a.png", "C:\\a.png", "file:a.png", ""] {
            assert!(join_relative(&base, bad).is_err(), "{bad}");
        }
    }
}
