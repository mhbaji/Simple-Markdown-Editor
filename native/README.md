# Simple Editor Markdown (native)

Editor file `.md` untuk Windows, ditulis dengan Rust dan egui. Tanpa WebView.

## Menjalankan
    cargo run --release            # coba langsung
    cargo build --release          # hasil: target\release\simple-md.exe

Jangan menilai RAM dari `cargo run` tanpa `--release`.
File `.exe` bisa disalin ke mana saja. Agar klik dua kali membuka `.md`:
klik kanan file, Buka dengan, Pilih aplikasi lain, pilih `simple-md.exe`, lalu "Selalu".

## Fitur
- Banyak tab, beberapa folder sekaligus dengan pohon direktori, seret-lepas file atau folder
- Mode Baca, Berdampingan, Edit; nomor baris; cari dan ganti
- Simpan mempertahankan CRLF/BOM dan memperingatkan perubahan dari luar

## Pintasan
| Tombol | Fungsi |
|---|---|
| Ctrl+N / O / Shift+O | Baru, buka file, tambah folder |
| Ctrl+S / Shift+S | Simpan, simpan sebagai |
| Ctrl+W / Ctrl+Tab | Tutup tab, pindah tab |
| Ctrl+1 / 2 / 3 | Baca, berdampingan, edit |
| Ctrl+Shift+E | Tampilkan/sembunyikan Explorer |
| Ctrl+F / B / I | Cari, tebal, miring |

## Belum ada (ada di versi Tauri)
Daftar isi, cetak/PDF, selaras gulir, installer. HTML di dalam `.md` tidak dirender,
dan gambar dari internet ditampilkan sebagai tautan.

## Uji
    cargo test
