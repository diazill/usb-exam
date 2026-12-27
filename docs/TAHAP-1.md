# Tahap 1 — Pondasi + uji coba

Status (27 Desember 2026): **kode selesai, pengujian belum lengkap.** Login Google (T1) lolos sampai kolom password.

Belum selesai:

| Yang kurang | Menunggu |
|---|---|
| CBT → spada → kuis sampai selesai (**paling penting**) | Kuis percobaan dan sertifikat HTTPS spada |
| Login Google sampai masuk dengan akun kampus | Akun Google kampus |
| Uji di Windows 11, RAM 4 GB, HDD | Laptop spek rendah (belum ada) |
| Perbandingan RAM dan waktu buka dengan SEB (T3) | SEB dan USB Exam di laptop yang sama |
| Filter alamat di config kampus masih mati | Keputusan tim IT |

## Yang sudah dibuat

| Bagian | Isi | Status |
|---|---|---|
| `crates/seb-config` | Membuka `.seb` (plnd/pswd/pwcc), membaca pengaturan PRD Lampiran A, cek password keluar, alat `seb-inspect` | ✅ 14 tes lulus; config ujian asli berhasil dibuka |
| `crates/url-policy` | Filter alamat (wildcard & regex SEB, blokir menang, hanya https) | ✅ 7 tes lulus |
| `crates/exam-key` | Browser Exam Key + header untuk Moodle (dipakai Tahap 4) | ✅ 5 tes lulus |
| `app/` | Aplikasi Tauri: password masuk → siakad layar penuh → bilah alat → password keluar | ✅ sudah dijalankan di Windows 10 dan 11 (lihat hasil uji) |
| `.github/workflows/ci.yml` | Tes di Linux + Windows, build `.exe` + installer NSIS | ✅ berjalan di GitHub; installer dihasilkan |

Kebutuhan PRD yang dicakup: FR-CFG-01..05, FR-BRW-01..07, FR-EXT-01.
Pengunci Windows (tombol, screenshot, aplikasi terlarang, dll.) ada di Tahap 2, lihat [KEAMANAN.md](KEAMANAN.md).

## Cara mendapatkan file `.exe`

1. Buat repo di GitHub dan push branch ini.
2. Buka tab **Actions** → workflow **CI** → unduh artefak `usb-exam-windows-x64-...`.
3. Isinya: `usb-exam.exe` (langsung jalan) dan installer `USB Exam_<versi>_x64-setup.exe`.

> Installer belum ditandatangani. Windows akan menampilkan SmartScreen: klik **More info → Run anyway**.

## Cara menjalankan untuk tes

```bat
:: Mode jendela biasa (lebih mudah saat tes, hanya build debug)
usb-exam.exe "C:\path\ujian.seb" --windowed

:: Mode ujian (layar penuh)
usb-exam.exe "C:\path\ujian.seb"
```

Atau pasang lewat installer, lalu klik dua kali file `.seb`.

Variabel lingkungan untuk eksperimen (set di `cmd` sebelum menjalankan):

| Variabel | Fungsi |
|---|---|
| `USB_EXAM_LOG=debug` | Log lebih rinci di konsol (build debug) |
| `USB_EXAM_USER_AGENT=...` | Ganti user agent (untuk T1 jika Google menolak) |
| `USB_EXAM_WEBVIEW_ARGS=...` | Argumen WebView2 tambahan (untuk eksperimen hemat RAM), mis. `--renderer-process-limit=1`. Hanya build debug. |

## Checklist uji

Catat hasil di tabel bawah untuk setiap laptop uji.

### A. Gerbang keputusan (wajib lulus)

- [ ] **T1 — Login Google**: login siakad dengan akun Google kampus berhasil (tidak muncul "This browser or app may not be secure").
  - Jika gagal: catat pesan persisnya, lalu coba lagi dengan `USB_EXAM_USER_AGENT` berisi user agent Edge terbaru.
  - Perhatikan juga apakah login Google memakai **popup**. USB Exam mengubah popup menjadi halaman di jendela yang sama; jika login jadi macet, catat.
- [ ] **T3 — RAM**: bandingkan dengan SEB (lihat bagian C).

### B. Fungsi

- [ ] Klik file `.seb` → muncul kotak **password masuk**
- [ ] Password salah → pesan "Password salah." dan tetap di kotak password
- [ ] Password benar → siakad terbuka, bilah alat biru di atas
- [ ] Menu CBT → link ke spada terbuka **di jendela yang sama** (bukan jendela baru)
- [ ] Login spada, buka kuis, masukkan passcode, kerjakan soal
- [ ] Tombol Kembali / Beranda / Muat ulang berfungsi
- [ ] Klik kanan dan unduhan sesuai config (cek dengan `seb-inspect --raw`: `enableRightMouse`, `allowDownloads`)
- [ ] Alamat di luar filter (jika filter aktif) diblokir dengan pesan di bilah alat
- [ ] **Keluar** → kotak password keluar → password salah ditolak, benar menutup aplikasi
- [ ] Tombol X / Alt+F4 tidak menutup jendela selama ujian (Alt+F4 baru benar-benar diblokir di Tahap 2)
- [ ] Membuka USB Exam kedua kali saat sudah berjalan → tidak membuka jendela baru
- [ ] Setelah keluar, buka lagi → harus login ulang (cookie terhapus)

### C. Pengukuran (Win 11, RAM 4 GB, HDD)

Ukur **SEB asli** dan **USB Exam** dengan config & alur yang sama, laptop baru dinyalakan ulang.

| Ukuran | Cara | SEB | USB Exam |
|---|---|---|---|
| Waktu dari klik config sampai siakad tampil | stopwatch | | |
| RAM saat halaman kuis spada terbuka | Task Manager → Details: jumlahkan `usb-exam.exe` + semua `msedgewebview2.exe` (atau SEB + proses CEF-nya) | | |
| CPU saat diam 1 menit di halaman kuis | `ukur-ram.ps1`, kolom `cpu_persen` | | |
| Kelancaran pindah soal | subjektif (lancar / agak lambat / macet) | | |

SEB mematikan Task Manager dan menutupi layar, jadi RAM-nya dicatat dengan skrip
[`tools/ukur-ram.ps1`](../tools/ukur-ram.ps1) yang dijalankan **sebelum** membuka SEB/USB Exam:

```bat
powershell -ExecutionPolicy Bypass -File ukur-ram.ps1
```

Skrip mencatat RAM dan CPU tiap 5 detik ke file CSV di Desktop (SEB + semua proses CEF-nya, USB Exam + semua proses WebView2-nya).
Selesai ujian coba, kembali ke jendela PowerShell dan tekan Ctrl+C, lalu buka CSV-nya di Excel.

Ulangi pengukuran RAM USB Exam dengan `USB_EXAM_WEBVIEW_ARGS=--renderer-process-limit=1` untuk melihat pengaruhnya
(hanya build debug: `cargo build -p usb-exam`; bandingkan dengan build debug tanpa variabel ini).

### D. Hasil per laptop

| Laptop | Windows | T1 Google | Fungsi (B) | RAM USB Exam / SEB | Catatan |
|---|---|---|---|---|---|
| | | | | | |

## Hal yang belum pasti (dicek saat uji)

- **Multi-webview Tauri** (fitur `unstable`): bilah alat dan halaman ujian dalam satu jendela. Jika tampilan aneh (bilah alat hilang, halaman menutupi bilah alat), catat — cadangannya bilah alat sebagai jendela terpisah (ARSITEKTUR T2).
- **Login Google lewat popup** (lihat A).
- Profil browser dihapus saat keluar; jika file masih terkunci, dihapus saat aplikasi dibuka berikutnya.

## Pengembangan di Linux

```bash
# Tes semua crate logika
cargo test -p seb-config -p url-policy -p exam-key

# Lihat isi config (.seb)
cargo run -p seb-config --bin seb-inspect -- "path/ke/file.seb"

# Tes dengan config ujian asli (tidak ada di git)
USB_EXAM_REAL_SEB=path/ke/file.seb USB_EXAM_REAL_PASSWORD=... cargo test -p seb-config -- --ignored
```

Menjalankan aplikasi di Linux butuh `libwebkit2gtk-4.1-dev` (belum terpasang di komputer ini).
Cek kompilasi untuk Windows dari Linux: `cargo check -p usb-exam --target x86_64-pc-windows-gnu`
(butuh `x86_64-w64-mingw32-windres` dari paket `mingw-w64`).

## Hasil uji 1 — 22 Desember 2026

Laptop: Windows 10, RAM 2 GB, HDD (di bawah target minimal 4 GB). Dijalankan dengan menyeret `.seb` ke `usb-exam.exe`.

| Poin | Hasil |
|---|---|
| Password masuk → siakad layar penuh + bilah alat | ✅ |
| Login siakad (username/password) | ✅ |
| Login Google (T1) | ✅ Google menerima USB Exam (sampai kolom password, diuji dengan akun Gmail) |
| CBT → spada | ⏳ belum bisa (belum ada ujian aktif) |
| RAM USB Exam di halaman login siakad | **104 MB** (1 proses aplikasi + 4 proses WebView2) — belum dibandingkan SEB |
| Kondisi laptop saat uji | Memory 88%, Disk 100% (Windows Defender memindai file baru) |

Temuan dan perbaikan:

1. **Layar putih beberapa detik sebelum kotak password** — WebView2 lambat menyala di RAM 2 GB + HDD.
   → Jendela kini dibuat tersembunyi dan baru tampil saat UI siap (cadangan: tampil setelah 15 detik).
2. **Jam laptop mundur (23 Juli 2026) → siakad ditolak "Your clock is behind"**, dan halaman error bawaan
   WebView2 punya tombol *Advanced* untuk melewati peringatan.
   → Error sertifikat kini **selalu dibatalkan** (tanpa pilihan melewati) dan diganti layar
   "Koneksi tidak aman" berbahasa Indonesia dengan tombol *Coba lagi*.
   → Jam yang mundur dideteksi (lebih awal dari waktu build) dan diperingatkan di layar password masuk.
3. Alt+Tab ke aplikasi lain masih bisa — sesuai rencana, diblokir di Tahap 2.

Yang perlu dicoba berikutnya: klik tombol **Google** di halaman login siakad (T1), dan uji ulang dengan jam laptop yang salah
untuk melihat layar "Koneksi tidak aman".

## Hasil uji 2 — 22 Desember 2026

Laptop yang sama (Win 10, RAM 2 GB, HDD), build dengan perbaikan uji 1.

| Poin | Hasil |
|---|---|
| Kotak putih saat dibuka | ✅ hilang |
| RAM USB Exam setelah login siakad | **121 MB** (1 proses aplikasi + 7 proses WebView2) |
| Login Google (T1) | ✅ halaman login Google terbuka dan menerima email sampai kolom password |
| OTP siakad diminta lagi setiap dibuka | Sesuai config (`examSessionClearCookiesOnStart/End`, `removeBrowserProfile` = true). Catatan: kode belum mengikuti nilai `false` — selalu menghapus. |

**Gerbang keputusan Tahap 1:** T1 ✅. T3 (RAM) menjanjikan; perbandingan dengan SEB di laptop yang sama masih ditunda.

Belum diuji: CBT → spada (menunggu ujian aktif & sertifikat spada), laptop RAM 4 GB, perbandingan RAM dengan SEB.

## Hasil uji 3 — 27 Desember 2026

PC pengembang (Windows 11 Pro, Ryzen 5 5500, RAM 16 GB, SSD). Speknya jauh di atas target, jadi hasil ini **hanya membuktikan fungsi**,
bukan kecepatan atau RAM di laptop mahasiswa. Sebagian besar memakai build debug dan config contoh.

| Poin | Hasil |
|---|---|
| Pilih file `.seb` → password masuk → halaman ujian tampil | ✅ |
| Beranda, Muat ulang, Keluar, panel Wi-Fi (buka/tutup) | ✅ |
| Alt+Tab, tombol Windows, Alt+F4 ditahan sejak layar awal | ✅ |
| CBT → spada | ⏳ belum bisa |
| Menyambung ke Wi-Fi | ⏳ PC ini tidak punya Wi-Fi aktif |
| RAM dan waktu buka | Tidak dicatat: tidak mewakili laptop target |
