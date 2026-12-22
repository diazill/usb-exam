# USB Exam

Browser ujian ringan untuk Windows, pengganti Safe Exam Browser (SEB) di laptop low-end mahasiswa.
Mac tetap memakai SEB asli dengan file config `.seb` yang sama.

Status: **Tahap 1 (pondasi)** — kode selesai, belum dites di Windows. Lihat [docs/TAHAP-1.md](docs/TAHAP-1.md).

## Dokumen

- [docs/PRD.md](docs/PRD.md) — kebutuhan produk (apa yang harus bisa dilakukan aplikasi)
- [docs/ARSITEKTUR.md](docs/ARSITEKTUR.md) — gambar teknis: bagian program, alur sesi, pemulihan, keamanan
- [docs/RENCANA.md](docs/RENCANA.md) — rencana pembuatan aplikasi (teknologi, fitur, tahapan, risiko)
- Catatan internal tim IT (pekerjaan di luar aplikasi, config ujian asli) ada di `private/` dan tidak masuk git
- [docs/CONFIG-SEB.md](docs/CONFIG-SEB.md) — format file `.seb` dan isi config ujian lama

## Folder `private/`

Untuk file sensitif (config `.seb` asli, hasil dekripsi, catatan password).
**Tidak boleh masuk git**, karena repo ini rencananya open source (syarat SignPath).
