# Lisensi pihak ketiga

`usb-exam.exe` berisi ratusan library open source. Lisensinya (MIT, Apache-2.0, BSD, ISC, dll.)
mewajibkan teks lisensi dan nama pembuatnya ikut disertakan saat aplikasi dibagikan.

File [`app/src-tauri/lisensi-pihak-ketiga.html`](../../app/src-tauri/lisensi-pihak-ketiga.html) berisi semuanya.
Installer memasangnya di folder aplikasi, bersama `LICENSE.txt` (lisensi USB Exam sendiri).

## Membuat ulang

Perlu dilakukan setiap kali `Cargo.lock` berubah (library ditambah, dihapus, atau diperbarui).
CI gagal jika file ini tidak sesuai `Cargo.lock`.

```bash
cargo install cargo-about --locked --features cli --version 0.9.3   # sekali saja
cargo fetch --locked
cargo about generate --frozen --fail tools/lisensi/about.hbs -o app/src-tauri/lisensi-pihak-ketiga.html
```

Lalu commit file hasilnya. Jangan mengubah file HTML itu secara manual.

- Versi `cargo-about` harus sama dengan di `.github/workflows/ci.yml` (0.9.3), supaya hasilnya sama persis.
- Aturan ada di [`about.toml`](../../about.toml): hanya library yang masuk ke `.exe` Windows x64,
  dan hanya lisensi yang ada di daftar `accepted`.
- Jika muncul error lisensi tidak diterima, **periksa dulu lisensi library baru itu** sebelum
  menambahkannya ke `accepted`. Lisensi copyleft kuat (GPL, AGPL) tidak boleh dipakai.
- Template tampilan: [`about.hbs`](about.hbs).
