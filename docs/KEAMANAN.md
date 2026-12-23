# Keamanan USB Exam

| | |
|---|---|
| Versi | 0.1 (draf) |
| Tanggal | 23 Desember 2026 |
| Terkait | [PRD.md](PRD.md), [ARSITEKTUR.md](ARSITEKTUR.md) |

## 1. Prinsip

1. **Tidak ada aplikasi di laptop mahasiswa yang 100% tidak bisa dibobol.** Laptop milik mahasiswa; orang yang cukup mahir selalu bisa mengutak-atik apa pun yang berjalan di sana. Karena itu keamanan dibuat **berlapis**.
2. **Lapisan terkuat ada di server.** Spada (Moodle) memeriksa bahwa permintaan datang dari USB Exam dengan config ujian yang benar. Pemeriksaan di server tidak bisa diubah dari laptop.
3. **Keamanan tidak bergantung pada kode yang dirahasiakan.** Kode sumber USB Exam terbuka. Rahasia (password config, rahasia BAASI) tidak pernah ditulis di kode atau di repo.
4. **Gagal sebelum ujian = tidak mengunci apa pun.** Pengunci baru dipasang setelah password masuk benar.

## 2. Lapisan

| Lapis | Isi | Di mana | Tahap |
|---|---|---|---|
| 1. Server | Spada hanya menerima USB Exam (kunci browser), batasi jaringan kampus, satu login per akun | Moodle + aplikasi | 4 |
| 2. Penguncian Windows | Tombol, jendela di atas, anti tangkap layar, aplikasi terlarang, layar, mesin virtual, remote | Aplikasi | **2** |
| 3. Browser | Klik kanan, DevTools, cetak, copy-paste, simpan password, seret file | Aplikasi | 2–3 |
| 4. Anti-bongkar | Code signing, cek file sendiri, deteksi debugger, blokir DLL asing | Aplikasi | 5 |
| 5. Password config | Password masuk/keluar minimal 12 karakter acak | Pembuat config | — |
| 6. Uji keamanan | Uji otomatis + daftar uji "coba bobol" | Repo + laptop uji | setiap tahap |

## 3. Tahap 2: penguncian Windows

Kode: crate `lockdown` dan `app/src-tauri/src/guard.rs`.

| Fitur | Cara | Catatan |
|---|---|---|
| Blokir tombol (FR-LCK-01) | Hook keyboard tingkat rendah | Alt+Tab, Alt+Esc, Ctrl+Esc, Ctrl+Shift+Esc, tombol Windows, tombol menu, PrintScreen, F1–F12, Esc, Alt+F4, sesuai config. Ctrl+Alt+Del dan Windows+L **tidak bisa** diblokir dengan hook (Tahap 3). |
| Jendela selalu di atas (FR-LCK-02) | Layar penuh + *always on top*, fokus dikembalikan setiap 2 detik | Taskbar tertutup jendela layar penuh. Menyembunyikan taskbar secara permanen menunggu jurnal pemulihan (Tahap 3). |
| Anti tangkap layar (FR-LCK-03) | `SetWindowDisplayAffinity` (lewat Tauri `set_content_protected`) | Screenshot/rekam layar/aplikasi meeting melihat jendela hitam. |
| Aplikasi terlarang (FR-LCK-04, 11) | Daftar proses setiap 2 detik | Daftar = `prohibitedProcesses` di config **+ daftar bawaan** aplikasi remote (AnyDesk, RustDesk, UltraViewer, TeamViewer, Parsec, VNC, spacedesk, dll.). Ada tombol "Tutup aplikasi". |
| Layar (FR-LCK-05) | `QueryDisplayConfig` (jalur tampilan aktif) | Mode Duplicate tetap terhitung 2 layar. Ada tombol "Pakai layar laptop saja" (= Windows+P → PC screen only). |
| Mesin virtual (FR-LCK-06) | Vendor hypervisor (CPUID) + data BIOS | Bit hypervisor saja **tidak** dipakai, karena Windows 11 dengan VBS/Memory integrity juga menyalakannya. |
| Remote Desktop (FR-LCK-07) | `SM_REMOTESESSION`, `SM_REMOTECONTROL` | |

Selama ada pelanggaran, halaman ujian **disembunyikan** dan layar kunci tampil. Ujian lanjut sendiri setelah masalahnya selesai.

Mode `--windowed` (pengembangan) tidak memblokir tombol dan tidak memaksa jendela di atas.

## 4. Kode BAASI (layar yang tidak bisa diperiksa)

Beberapa laptop tidak melaporkan jenis layarnya ke Windows (mis. driver grafis belum terpasang). Akibatnya tidak bisa dipastikan apakah layar itu layar bawaan laptop. Untuk keadaan **ini saja**, keputusan diserahkan ke BAASI.

| Keadaan | Tindakan |
|---|---|
| Jelas 1 layar laptop | Lanjut |
| Jelas 2 layar atau lebih / monitor luar saja | Pesan "cabut kabel / pakai layar laptop saja". **Kode BAASI tidak berlaku.** |
| Tidak pasti | "Bawa laptop ke BAASI." Muncul **kode laptop**, BAASI memasukkan **kode buka**. |

### Cara kerja

```
rahasia BAASI ──PBKDF2-SHA256 (200.000 putaran, garam = tag ujian)──► kunci ujian
kunci ujian disimpan di config .seb (kunci "usbExamBaasi": { tag, key })

layar mahasiswa: kode laptop = <tag ujian> <tantangan acak>, mis. "Q7KD ABC-DEF"
alat BAASI:      kode buka = HMAC-SHA256(kunci ujian, tag | tantangan) → 6 angka
```

- Rahasia BAASI **tidak ada** di aplikasi, repo, maupun config. Hanya diketik di alat BAASI.
- Config hanya berisi kunci turunan untuk satu ujian, dan config terkunci dengan password masuk.
- Tantangan acak setiap kali, jadi kode buka tidak bisa dipakai di laptop lain atau dipakai ulang.
- Salah 5 kali → kode laptop diganti.
- Setiap pemakaian dicatat di log aplikasi.
- Config tanpa kunci BAASI: keadaan tidak pasti mengikuti `allowedDisplaysIgnoreFailure` (jika `false`, ujian tidak bisa lanjut di laptop itu).
- SEB asli (Mac) mengabaikan kunci `usbExamBaasi`.

### Alat

| Alat | Untuk |
|---|---|
| `baasi pasang <asal.seb> <hasil.seb>` | Menambahkan kunci BAASI ke config ujian (sekali per ujian, oleh pembuat config) |
| `tools/kode-baasi.html` | Membuat kode buka di meja BAASI. Berjalan tanpa internet, di HP atau PC. |
| `baasi kode <kode laptop>` | Sama dengan halaman di atas, lewat terminal |

Password masuk dibaca dari `SEB_PASSWORD`, rahasia BAASI dari `BAASI_RAHASIA`; jika kosong, ditanyakan.

### Mode demo (latihan)

Laptop dengan masalah layar jarang ditemui. Supaya alurnya bisa dicoba di laptop normal:

```powershell
# 1. Siapkan config (sekali): ditanya password masuk dan rahasia BAASI (2x)
.\baasi.exe pasang "ujian.seb" "ujian-baasi.seb"

# 2. Buka USB Exam dengan mode demo
& "$env:LOCALAPPDATA\USB Exam\usb-exam.exe" --demo-baasi "ujian-baasi.seb"
```

Setelah password masuk, layar "Layar tidak dapat diperiksa (DEMO)" muncul dengan kode laptop.
Buat kode buka di `kode-baasi.html`, ketik di laptop, lalu ujian lanjut.

Mode demo hanya **menambah** kunci, tidak melonggarkan apa pun: kode buka tetap harus dibuat dengan rahasia BAASI yang benar. Pemeriksaan lain (aplikasi terlarang, 2 layar, VM, remote) tetap berjalan seperti biasa.

> Ganti rahasia BAASI cukup dengan memakai rahasia baru saat `baasi pasang` untuk config berikutnya. Aplikasi tidak perlu dibuild ulang.

## 5. Daftar uji "coba bobol" Tahap 2

Dijalankan di laptop Windows uji dengan build terbaru (bukan `--windowed`).

| ID | Coba | Hasil yang diharapkan |
|---|---|---|
| K1 | Alt+Tab, tombol Windows, Ctrl+Esc, Alt+Esc | Tidak terjadi apa-apa |
| K2 | Ctrl+Shift+Esc | Task Manager tidak terbuka |
| K3 | PrintScreen, Windows+Shift+S | Tidak ada tangkapan layar |
| K4 | Rekam layar dengan OBS/Game Bar dari awal | Jendela USB Exam hitam di rekaman |
| K5 | Jalankan AnyDesk sebelum membuka ujian | Layar kunci "Tutup aplikasi terlarang" |
| K6 | Jalankan aplikasi terlarang di tengah ujian | Layar kunci dalam ±2 detik; hilang setelah aplikasi ditutup |
| K7 | Tombol "Tutup aplikasi" | Aplikasi tertutup, ujian lanjut |
| K8 | Colok HDMI mode Duplicate | Layar kunci "Terdeteksi 2 layar" |
| K9 | Colok HDMI mode Extend | Layar kunci "Terdeteksi 2 layar" |
| K10 | Tombol "Pakai layar laptop saja" | Kembali 1 layar, ujian lanjut |
| K11 | Buka di VirtualBox/VMware | Layar kunci "Mesin virtual terdeteksi" |
| K12 | Buka lewat Remote Desktop | Layar kunci "Remote Desktop terdeteksi" |
| K13 | Laptop Windows 11 dengan Memory integrity menyala | **Tidak** dianggap mesin virtual |
| K14 | Laptop dengan driver grafis dasar | Layar kunci "Bawa ke BAASI" + kode laptop |
| K15 | Kode buka benar dari `kode-baasi.html` | Ujian lanjut |
| K16 | Kode buka laptop lain / salah 5 kali | Ditolak / kode laptop berganti |
| K17 | Keluar dengan password keluar | Semua tombol normal lagi |
