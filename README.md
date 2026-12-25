# Simple Editor Markdown

Viewer dan editor file `.md` yang ringan untuk Windows (Tauri 2 + TypeScript).

## Menjalankan

Butuh Node.js, Rust, dan C++ Build Tools (sama seperti proyek Tauri lain).
Sebaiknya pindahkan folder ini keluar dari OneDrive sebelum `npm install`.

    npm install
    npm run tauri dev      # mode pengembangan
    npm run tauri build    # membuat installer .exe

Installer ada di `src-tauri/target/release/bundle/nsis/`.

## Fitur
- Mode Baca, Berdampingan, dan Edit
- Buka, simpan, seret-lepas, klik dua kali file .md
- Daftar isi, tabel, daftar tugas, sorot kode, gambar lokal
- Cari dan ganti, tema terang/gelap, cetak atau simpan PDF

## Pintasan
| Tombol | Fungsi |
|---|---|
| Ctrl+N / O / S | Baru, buka, simpan |
| Ctrl+Shift+S | Simpan sebagai |
| Ctrl+1 / 2 / 3 | Baca, berdampingan, edit |
| Ctrl+Shift+O | Daftar isi |
| Ctrl+P | Cetak |
| Ctrl+B / I / K | Tebal, miring, tautan (di editor) |
| Ctrl+F | Cari dan ganti (di editor) |

## Uji
    cargo test --manifest-path src-tauri/Cargo.toml
    npm run build && python test/ui.py    # butuh Playwright untuk Python
