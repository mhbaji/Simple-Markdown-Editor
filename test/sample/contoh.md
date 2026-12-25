---
judul: Contoh
---
# Simple Editor Markdown

Teks **tebal**, _miring_, ~~coret~~, dan [tautan](https://example.com). Lihat [bagian tabel](#tabel).

## Daftar tugas
- [x] Buka file
- [ ] Simpan file

## Tabel
| Bagian | Teknologi | Bobot |
|:---|:---:|---:|
| Editor | CodeMirror 6 | 1 |
| Render | markdown-it | 2 |

## Kode
```js
const halo = (nama) => `Halo, ${nama}`;
```

> Kutipan singkat.

## Gambar lokal
<img src="logo.svg" width="96">

<script>window.__xss = 1</script>
<img src="x:bad" onerror="window.__xss = 2">
<div style="position:fixed;inset:0;background:red">tidak boleh menutupi</div>
[jahat](javascript:alert(1))
