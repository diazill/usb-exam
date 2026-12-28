# Merilis versi baru

Aplikasi yang sudah terpasang memperbarui diri dari GitHub Releases repo ini.

## Sekali saja: simpan kunci tanda tangan

Pembaruan hanya diterima jika ditandatangani dengan kunci kampus. Kunci ada di `private/update/` (tidak masuk git).

1. GitHub → repo → **Settings → Secrets and variables → Actions → New repository secret**:
   - `TAURI_SIGNING_PRIVATE_KEY`: isi file `usb-exam-update.key`
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: isi file `password.txt`
2. Simpan salinan kedua file di tempat aman di luar laptop ini.

- **Kunci hilang:** aplikasi yang sudah terpasang tidak bisa menerima pembaruan lagi; semua mahasiswa harus memasang ulang.
- **Kunci bocor:** orang lain bisa membuat pembaruan palsu. Jangan dikirim lewat chat atau email.

## Setiap rilis

1. Naikkan `version` di `Cargo.toml` (bagian `[workspace.package]`), jalankan `cargo check`, lalu commit bersama `Cargo.lock`.
   Jika `Cargo.lock` berubah, buat ulang daftar lisensi pihak ketiga ([tools/lisensi/README.md](../tools/lisensi/README.md)); CI gagal jika lupa.
2. Tunggu CI lulus dan coba installernya di laptop uji.
3. Buat tag dengan nomor yang sama, lalu push:

   ```bash
   git tag v0.2.0
   git push origin v0.2.0
   ```

Workflow **Rilis** membangun, menandatangani, dan menerbitkannya. Begitu terbit, semua laptop yang membuka USB Exam langsung mendapatkannya.

**Jangan merilis di hari ujian.** Jika versi baru bermasalah, rilis versi perbaikan dengan nomor lebih tinggi; aplikasi tidak bisa turun versi sendiri.

## Yang terjadi di laptop mahasiswa

- Diperiksa di layar awal: saat aplikasi dibuka dan saat "Cek ulang" ditekan. Tidak diperiksa jika aplikasi dibuka dengan klik dua kali file `.seb`, dan tidak pernah saat ujian.
- Unduhan berjalan sambil layar awal tetap bisa dipakai. Jika file ujian dibuka sebelum selesai, pemasangan ditunda.
- Setelah terpasang, USB Exam terbuka lagi sendiri.
- Tidak ada internet: aplikasi tetap bisa dipakai dengan versi yang ada.
