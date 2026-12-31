# Simple Editor Markdown (native)

Editor teks ringan untuk Windows, ditulis dengan Rust dan egui. Tanpa WebView.

## Menjalankan
    cargo run --release            # coba langsung
    cargo build --release          # hasil: target\release\simple-md.exe

Jangan menilai RAM dari `cargo run` tanpa `--release`.
File `.exe` bisa disalin ke mana saja. Agar klik dua kali membuka suatu jenis file:
klik kanan file, Buka dengan, Pilih aplikasi lain, pilih `simple-md.exe`, lalu "Selalu".

## Jadikan aplikasi default
    cargo build --release
    powershell -ExecutionPolicy Bypass -File register.ps1
Lalu pilih di Settings > Apps > Default apps. Jalankan lagi setelah build ulang.

## Fitur
- Satu jendela: klik dua kali file saat aplikasi terbuka menambah tab
- Tab yang belum ditutup dibuka lagi saat aplikasi dijalankan kembali
- Membuka semua file teks (UTF-8 dan UTF-16); file biner ditolak
- Pratinjau: Markdown, HTML (disederhanakan), SVG, CSV/TSV (tabel), JSON (dirapikan)
- File di atas 256 KB dibuka baca-saja agar hemat RAM, dengan tombol "Tetap edit". Batas 10 MB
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
gambar dari internet ditampilkan sebagai tautan, dan CSS/JavaScript halaman HTML
hanya berlaku lewat tombol "Buka di browser".

## Uji
    cargo test
