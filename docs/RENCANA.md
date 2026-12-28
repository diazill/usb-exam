# Rencana USB Exam

Terakhir diperbarui: 28 Desember 2026

## 1. Latar belakang

- SEB versi Windows berat di laptop low-end karena membawa Chromium sendiri (CefSharp).
- Pengguna Mac sedikit → **Mac tetap pakai SEB asli** (sudah ringan, memakai mesin Safari).
- Pengguna Windows memakai **USB Exam**, dengan file `.seb` yang sama.

## 2. Target perangkat

| Kelompok | Spek | Status |
|---|---|---|
| Patokan utama | Win 11, RAM 4 GB, HDD | Didukung |
| Mayoritas | Win 11, RAM 4 GB, SSD | Didukung |
| Win 10 | 22H2, RAM ≥ 4 GB | Didukung |
| Windows ARM | Snapdragon | Opsional |
| MacBook | — | SEB asli |
| RAM 2 GB / Win 7 | — | Tidak didukung (pakai komputer lab) |

## 3. Alur ujian (yang dipakai sekarang)

```
1. Pengawas klik file config (.seb) & ketik password MASUK   (anti-joki)
2. Siakad terbuka → mahasiswa login (email Google kampus)    → cek lunas & absensi
3. Menu CBT di siakad → pilih mata kuliah → link ke spada
4. Spada terbuka (jendela yang sama) → login spada
5. Pilih ujian → pengawas mengetik passcode soal (per mata kuliah)
6. Mengerjakan
7. Selesai → password KELUAR → laptop kembali normal
```

- Satu config per hari, berlaku untuk beberapa mata kuliah.
- Password masuk & keluar per hari (dari tabel jadwal).
- Siakad: milik vendor. Spada: Moodle 4.5+, dikelola tim IT kampus.

## 4. Teknologi

| Bagian | Pilihan |
|---|---|
| Bahasa | Rust |
| Kerangka | Tauri v2 (installer, updater, single-instance, asosiasi file `.seb`) |
| Mesin browser | WebView2 (Edge bawaan Windows) |
| API Windows | crate `windows` |
| Build & rilis | GitHub Actions + SignPath Foundation (code signing gratis, wajib open source) |
| Lisensi | MIT, hak cipta atas nama pribadi pengembang (diputuskan 28 Des 2026, lihat `LICENSE`) |
| Panel admin (opsional) | Belum diputuskan: framework web Rust (mis. Loco) atau Laravel PHP. Dibutuhkan sekitar Tahap 5. Lihat PRD 7.8. |

Catatan: framework web (Laravel PHP maupun framework Rust bergaya Laravel) hanya untuk panel di server.
Browser ujian di laptop tetap **Rust + Tauri**. Tampilan di dalam aplikasi (kotak password, layar terkunci) ditulis dengan HTML/CSS/JS.

## 5. Susunan kode (rencana)

```
usb-exam/
├── app/            aplikasi utama (Tauri): jendela, browser, alur ujian
├── seb-config/     membaca file .seb (gzip → prefix → RNCryptor v3 → gzip → plist)
├── lockdown-win/   semua pengunci Windows
├── exam-key/       kunci yang dikirim ke spada (Browser Exam Key)
├── docs/
└── private/        file sensitif, tidak masuk git
```

## 6. Fitur

### A. Membuka config
- USB Exam terdaftar sebagai pembuka file `.seb` di Windows.
- Muncul kotak **password masuk** → dekripsi config (lihat [CONFIG-SEB.md](CONFIG-SEB.md)).
- Password salah → ditolak.

### B. Browser
- Layar penuh, tanpa kolom alamat.
- **Satu jendela saja**: link yang minta jendela/tab baru (mis. link CBT siakad → spada) dibuka di jendela yang sama.
- Hanya alamat yang diizinkan: siakad, spada, login Google (`accounts.google.com` dll.), dan alamat pendukung (gambar, font).
- Profil browser sementara, dihapus saat keluar.
- Klik kanan, F12/devtools, print, download dimatikan.

### C. Pengunci Windows

| Fitur | Cara | Catatan |
|---|---|---|
| Blokir Alt+Tab, Win, Alt+F4, Esc, F1–F12, PrintScreen | keyboard hook (`WH_KEYBOARD_LL`) | perlu code signing agar tidak dicurigai antivirus |
| Taskbar disembunyikan, jendela selalu di atas | API jendela | |
| Anti screenshot / rekam layar | `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` | Win 10 2004+ |
| Menu Ctrl+Alt+Del | **dibiarkan** (keputusan 27 Des 2026), untuk menolong laptop yang macet | penutupan paksa memunculkan peringatan saat ujian dibuka lagi |
| Aplikasi terlarang | cek proses tiap 2–3 detik, daftar dari `prohibitedProcesses` di `.seb` | layar terkunci sampai ditutup |
| Mesin virtual | tanda hypervisor (CPUID), info BIOS | |
| Remote desktop | `SM_REMOTESESSION` | |
| Hanya 1 monitor | hitung monitor | |
| Clipboard | dikosongkan saat mulai, isi dari luar diblokir | |
| Desktop terpisah | `CreateDesktop` | **risiko**: perlu dites stabil dengan WebView2 |

### D. Keluar
- Password keluar dicocokkan dengan `hashedQuitPassword` (SHA-256) di `.seb`.
- Link "Quit" dari spada (opsional).
- Semua pengaturan Windows dikembalikan.

### E. Integrasi spada
- Kuis Moodle: "Require Safe Exam Browser: **Use SEB client config**" + daftar **Allowed browser exam keys** (kunci USB Exam + kunci SEB Mac).
- Chrome biasa ditolak walau tahu passcode.
- Tahap lanjut (opsional): Config Key sesuai protokol SEB.

**Keputusan 28 Desember 2026: ditunda.** Ujian dilaksanakan onsite, dan password masuk, password keluar, serta passcode soal hanya diketik pengawas. Mahasiswa tidak tahu passcode, jadi kuis tidak bisa dibuka dari Chrome atau HP (Moodle meminta passcode lagi di setiap sesi browser baru). Pengganti sementara di pengaturan kuis Moodle:
- Passcode soal (*Require password*) diketik pengawas, tidak pernah diberitahukan ke mahasiswa.
- *Require network address*: hanya jaringan ruang ujian.
- *Block concurrent connections*: satu sesi per akun.

Browser Exam Key dibuat jika ujian dilaksanakan daring atau passcode sering bocor.

## 7. Optimasi laptop 4 GB + HDD

- WebView2: `--renderer-process-limit=1`, matikan fitur latar belakang.
- Cache & log minimal.
- Cek proses tiap 2–3 detik.
- Cek sisa RAM saat mulai, peringatkan jika kurang.
- Target: program < 10 MB, terbuka < 5 detik di HDD, RAM jauh di bawah SEB (angka pasti setelah pengukuran Tahap 1).

## 8. Tahapan

| Tahap | Isi | Kriteria lulus | Perkiraan |
|---|---|---|---|
| 1. Uji coba | **Tes login Google di WebView2 (paling awal)**, layar penuh, baca `.seb` + password masuk, siakad → CBT → spada satu jendela, password keluar | Login Google tidak ditolak; alur jalan; RAM & waktu buka dibandingkan SEB di Win 11 4 GB HDD | 1–2 minggu |
| 2. Pengunci dasar | tombol, anti screenshot, aplikasi terlarang, monitor, VM, remote | Tim IT mencoba "curang" dan gagal | 2–3 minggu |
| 3. Pengunci lanjutan | Peringatan ujian tidak ditutup dengan benar (sudah dibuat), clipboard, desktop terpisah (opsional) | Tutup paksa selalu memunculkan peringatan; pengaturan Windows tidak berubah | 1 minggu |
| 4. Integrasi spada (**ditunda**, lihat 6E) | Browser Exam Key, Quit link | Kuis menolak Chrome, menerima USB Exam & SEB Mac | 1–2 minggu |
| 5. Distribusi | installer per pengguna, update otomatis, panduan bergambar | Mahasiswa bisa pasang sendiri | 2–3 minggu |
| 6. Uji coba ujian | satu kelas | Tidak ada laptop bermasalah | 1 minggu |
| 7. Tanda tangan & rilis resmi | lisensi open source, code signing, rilis resmi | Installer dan `.exe` bertanda tangan sah; cek "Kunci keyboard" lolos di laptop uji dengan antivirus umum | Tergantung penerbit sertifikat |

### Langkah terakhir sebelum rilis resmi (Tahap 7)

1. ~~Tetapkan pemilik hak cipta, lalu tambahkan file `LICENSE`.~~ Selesai 28 Des 2026: MIT atas nama pribadi pengembang (diazill). Kampus tetap bebas memakai, mengubah, dan menyebarkan aplikasi ini sesuai lisensi MIT.
2. Daftar **SignPath Foundation** (gratis, ditinjau manual, bisa ditolak). Syaratnya antara lain lisensi open source, repo publik, dan MFA untuk semua anggota tim.
3. Cadangan jika ditolak atau lama: **Certum Open Source Code Signing** (berbayar, atas nama pribadi). Tanyakan dulu apakah dokumen Indonesia diterima dan apakah bisa dipakai dari GitHub Actions. Pilihan lain: sertifikat OV atas nama kampus.
4. Tambahkan tanda tangan ke `release.yml`. Urutannya: tanda tangan Windows dulu, baru tanda tangan update, karena tanda tangan Windows mengubah isi file.
5. Uji installer bertanda tangan di laptop uji, lalu rilis resmi.

Penandatanganan dilakukan terakhir, tetapi **pendaftarannya sebaiknya lebih awal** karena waktu tunggunya tidak pasti. Tanda tangan mengurangi peringatan SmartScreen dan kecurigaan antivirus, tetapi tidak menjamin hilang.

**Setelah Tahap 1: keputusan lanjut/berhenti.** Kalau Google menolak login atau penghematan kecil, berhenti dan evaluasi.

## 9. Laptop uji

- Win 11, 4 GB, HDD (patokan)
- Win 11, 4 GB, SSD
- Win 10 22H2
- Windows ARM (jika ada)
- MacBook + SEB asli

## 10. Risiko

1. **Google menolak login di WebView2** ("This browser or app may not be secure") → dites pertama kali.
2. WebView2 tidak stabil di desktop terpisah → cadangan: layar penuh + taskbar disembunyikan.
3. Antivirus salah deteksi (keyboard hook) → SignPath + lapor ke Microsoft.
4. Win 10 tanpa WebView2 → installer memasang runtime.
5. Mahasiswa membongkar aplikasi → tidak ada yang 100% aman; tetap pengawas + kunci diganti per ujian.
6. Pemulihan pengaturan Windows gagal → tes paling ketat.
7. File `.seb` juga dibuka SEB asli jika terpasang di laptop yang sama → installer mendeteksi dan menyarankan pilih satu.

## 11. Keputusan yang belum diambil

- [ ] Nama aplikasi final (sementara: USB Exam)
- [x] Lisensi: MIT, atas nama pribadi pengembang (28 Des 2026)
- [ ] Anggota tim & siapa yang bisa Rust
- [ ] Minimal Windows 10 22H2?
- [ ] Laptop Win 11 4 GB HDD khusus untuk tes

## 12. Masalah terbuka

- [ ] **Asal file config tidak diperiksa.** USB Exam membuka file `.seb` apa pun yang valid, jadi tidak bisa membedakan config buatan admin dengan config buatan mahasiswa sendiri (misalnya yang pengaturannya lebih longgar). Penanganannya belum diputuskan.
