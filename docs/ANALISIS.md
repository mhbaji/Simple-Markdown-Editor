# Simple Editor Markdown: Analisis dan Teknologi

Disusun: 25 Desember 2026

## 1. Kebutuhan
Membuka, membaca, dan mengedit file `.md` di Windows, dengan aplikasi yang kecil dan cepat dibuka.

## 2. Pilihan kerangka aplikasi

| Opsi | Ukuran | Kelebihan | Kekurangan |
|---|---|---|---|
| **Tauri 2** (dipilih) | Kecil, memakai WebView2 bawaan Windows | Sama dengan Simple 3D Viewer, akses file dibatasi ketat | Build pertama lama, butuh Rust |
| Electron | Besar, membawa Chromium sendiri | Ekosistem paling matang, semua JavaScript | Berlawanan dengan syarat "ringan" |
| .NET (WPF/WinUI) | Sedang | Asli Windows | Untuk pratinjau Markdown umumnya tetap perlu WebView2, kode tidak bisa dipakai ulang |
| Flutter | Sedang | Satu kode untuk desktop dan Android | Editor teks dan render Markdown kurang matang dibanding ekosistem web |
| Web/PWA | Paling kecil | Tanpa instalasi | Asosiasi file dan akses disk terbatas |

**Rekomendasi: Tauri 2.** Alasannya: ringan, Anda sudah memakainya, dan bisa diperluas ke Android nanti (perlu penyesuaian akses file).

## 3. Komponen

| Bagian | Dipakai | Alternatif | Alasan |
|---|---|---|---|
| Editor | CodeMirror 6 | Monaco, textarea | Monaco jauh lebih berat. Textarea tanpa sorot sintaks |
| Render | markdown-it | marked, remark | Sesuai CommonMark, mudah ditambah plugin, memberi nomor baris untuk selaras gulir |
| Pengaman HTML | DOMPurify | matikan HTML | File .md sering berisi HTML, jadi disaring, bukan dibuang |
| Sorot kode | highlight.js (set umum) | Shiki | Shiki lebih akurat tetapi lebih berat |
| UI | TypeScript polos | React, Svelte | Layar hanya satu, framework tidak diperlukan |
| Sistem | Rust, 5 perintah kecil | plugin fs | Hanya teks dan gambar yang bisa dibaca, penulisan hanya ke file teks |

## 4. Susunan kode

    index.html            kerangka layar
    src/main.ts           alur file, mode, pintasan, selaras gulir
    src/editor.ts         CodeMirror
    src/preview.ts        Markdown ke HTML yang aman
    src/files.ts          jembatan ke Rust dan dialog
    src/style.css         tema dan gaya cetak
    src-tauri/src/lib.rs  baca, tulis, gambar, file pembuka

## 5. Keputusan teknis
- **Akhir baris dan BOM dipertahankan**, agar file tidak berubah di luar bagian yang diedit. File dengan akhir baris campuran diseragamkan saat disimpan.
- **Simpan lewat file sementara**, supaya file asli tidak terpotong jika gagal.
- **Perubahan dari luar** (OneDrive, editor lain) terdeteksi saat menyimpan: timpa, muat ulang, atau batal.
- **Dokumen asing dianggap tidak tepercaya:** skrip dan style dibuang, tautan ke .exe dan sejenisnya tidak dibuka, path jaringan (`\\server\...`) pada gambar ditolak.
- **Gambar dari internet (https) tetap dimuat.** Server gambar bisa tahu file dibuka. Bisa dimatikan lewat CSP jika tidak diinginkan.

## 6. Status uji
Diuji di Linux (ruang kerja), bukan di Windows:
- Lulus: 3 tes Rust dan 22 pemeriksaan alur di browser dengan sisi Rust tiruan.
- Aplikasi asli: membuka file dari argumen, menampilkan gambar lokal, menyimpan.

**Belum diuji di Windows:** installer, klik dua kali file, seret-lepas asli, dialog buka/simpan, cetak, ukuran installer, dan pemakaian RAM.

## 7. Batasan 1.0 dan ide 1.1
- Satu file per jendela, belum ada tab.
- Hanya UTF-8, maksimal 10 MB.
- Gambar dengan path absolut tidak ditampilkan.
- Belum ada diagram Mermaid, rumus, simpan otomatis, dan ekspor HTML.
