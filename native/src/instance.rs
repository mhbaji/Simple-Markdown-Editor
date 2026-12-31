//! Hanya satu jendela: peluncuran berikutnya mengirim file ke aplikasi yang sudah
//! terbuka lewat soket lokal (127.0.0.1), lalu keluar.

use std::{
    collections::hash_map::RandomState,
    fs::{self, File},
    hash::{BuildHasher, DefaultHasher, Hash, Hasher},
    io::{Read, Write},
    net::{Ipv4Addr, Shutdown, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::mpsc::Sender,
    thread,
    time::Duration,
};

pub struct Primary {
    /// Kunci file dilepas otomatis oleh sistem saat proses berakhir, juga bila crash.
    _lock: File,
    listener: TcpListener,
    token: String,
}

pub enum Claim {
    /// Kita jendela utama.
    Primary(Primary),
    /// Sudah diteruskan ke jendela lain; proses ini selesai.
    Forwarded,
    /// Tidak bisa keduanya; jalan sendiri saja.
    Alone,
}

/// Folder penanda, dibedakan per lokasi .exe agar hasil build dan yang terpasang
/// tidak saling meneruskan.
pub fn folder() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_RUNTIME_DIR"))
        .or_else(|| std::env::var_os("HOME"))?;
    let mut h = DefaultHasher::new();
    std::env::current_exe().ok()?.hash(&mut h);
    Some(PathBuf::from(base).join("SimpleEditorMarkdown").join(format!("{:016x}", h.finish())))
}

pub fn claim(dir: &Path, paths: &[PathBuf]) -> Claim {
    let info = dir.join("instance");
    let lock = fs::create_dir_all(dir).ok().and_then(|()| {
        File::options().create(true).truncate(false).write(true).open(dir.join("lock")).ok()
    });
    let Some(lock) = lock else {
        return Claim::Alone;
    };
    // Beberapa file dibuka sekaligus berarti beberapa proses mulai bersamaan,
    // jadi yang kalah menunggu sampai jendela utama siap menerima.
    for _ in 0..50 {
        if lock.try_lock().is_ok() {
            return listen(lock, &info).map_or(Claim::Alone, Claim::Primary);
        }
        if send(&info, paths).is_some() {
            return Claim::Forwarded;
        }
        thread::sleep(Duration::from_millis(100));
    }
    Claim::Alone
}

fn listen(lock: File, info: &Path) -> Option<Primary> {
    let _ = fs::remove_file(info);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
    let token = format!("{:016x}", RandomState::new().hash_one(std::process::id()));
    let port = listener.local_addr().ok()?.port();
    let tmp = info.with_extension("tmp");
    fs::write(&tmp, format!("{port}\n{token}\n{}", std::process::id())).ok()?;
    fs::rename(tmp, info).ok()?;
    Some(Primary { _lock: lock, listener, token })
}

fn send(info: &Path, paths: &[PathBuf]) -> Option<()> {
    let text = fs::read_to_string(info).ok()?;
    let mut lines = text.lines();
    let port: u16 = lines.next()?.parse().ok()?;
    let token = lines.next()?;
    allow_focus(lines.next()?.parse().ok()?);

    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut message = format!("{token}\n");
    for p in paths {
        message.push_str(&p.to_string_lossy());
        message.push('\n');
    }
    stream.write_all(message.as_bytes()).ok()?;
    stream.shutdown(Shutdown::Write).ok()?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply).ok()?;
    (reply == "OK").then_some(())
}

/// Windows melarang aplikasi di latar belakang maju sendiri, kecuali diizinkan
/// oleh proses yang baru saja diklik pengguna (yaitu kita).
#[cfg(windows)]
fn allow_focus(pid: u32) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn AllowSetForegroundWindow(pid: u32) -> i32;
    }
    // Aman: hanya meneruskan sebuah angka ke Windows.
    unsafe {
        AllowSetForegroundWindow(pid);
    }
}

#[cfg(not(windows))]
fn allow_focus(_pid: u32) {}

impl Primary {
    /// Terima kiriman di thread terpisah. `wake` membangunkan jendela.
    pub fn serve(self, out: Sender<Vec<PathBuf>>, wake: impl Fn() + Send + 'static) {
        thread::spawn(move || {
            for mut stream in self.listener.incoming().flatten() {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut message = String::new();
                if (&stream).take(64 * 1024).read_to_string(&mut message).is_err() {
                    continue;
                }
                let mut lines = message.lines();
                if lines.next() != Some(self.token.as_str()) {
                    continue;
                }
                if out.send(lines.map(PathBuf::from).collect()).is_err() {
                    break;
                }
                let _ = stream.write_all(b"OK");
                wake();
            }
            // `self._lock` tetap dipegang selama thread ini hidup.
            drop(self._lock);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn peluncuran_kedua_meneruskan_file() {
        let dir = std::env::temp_dir().join(format!("smd-inst-{}", std::process::id()));
        let Claim::Primary(primary) = claim(&dir, &[]) else {
            panic!("yang pertama harus jadi utama");
        };
        let (tx, rx) = mpsc::channel();
        primary.serve(tx, || {});
        let files = [PathBuf::from("/a b/satu.md"), PathBuf::from("/dua.txt")];
        assert!(matches!(claim(&dir, &files), Claim::Forwarded));
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), files);
        assert!(matches!(claim(&dir, &[]), Claim::Forwarded));
        assert!(rx.recv_timeout(Duration::from_secs(2)).unwrap().is_empty());
    }
}
