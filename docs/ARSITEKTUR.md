# Arsitektur USB Exam

| | |
|---|---|
| Versi | 0.1 (draf) |
| Tanggal | 22 Desember 2026 |
| Berdasarkan | [PRD.md](PRD.md) v0.1 |
| Cakupan | Aplikasi Windows (Tahap 1–5). Panel admin (PRD 7.8) tidak termasuk. |

Dokumen ini adalah "gambar teknis": bagian-bagian program, tugasnya, cara mereka berhubungan, dan aturan yang wajib diikuti.
Kode ID seperti `FR-LCK-01` merujuk ke PRD.

---

## 1. Gambaran besar

```
┌──────────────────────────── Laptop mahasiswa (Windows) ─────────────────────────────┐
│                                                                                     │
│  usb-exam.exe  (satu proses Rust)                                                   │
│  ┌───────────────────────────────────────────────────────────────────────────────┐  │
│  │  Sesi Ujian (state machine)                                                   │  │
│  │     │            │              │              │               │              │  │
│  │     ▼            ▼              ▼              ▼               ▼              │  │
│  │  seb-config   Kebijakan URL  Browser        Pengunci        Pemulihan         │  │
│  │  (baca .seb)  (izin alamat)  (WebView2)     (lockdown)      (jurnal)          │  │
│  │                               │    ▲          │                │              │  │
│  │                     exam-key ─┘    │          └──── catat dulu ┘              │  │
│  │                     (header)       │                                          │  │
│  │                               UI lokal (HTML/JS): password, layar kunci,      │  │
│  │                               bilah alat, cek kesiapan                        │  │
│  └───────────────────────────────────────────────────────────────────────────────┘  │
│                                   │                                                 │
│                    proses msedgewebview2.exe (dikelola WebView2)                    │
└───────────────────────────────────┼─────────────────────────────────────────────────┘
                                    │ HTTPS
              ┌─────────────────────┼──────────────────────┐
              ▼                     ▼                      ▼
        siakad (vendor)      accounts.google.com     spada (Moodle, kampus)
                                                     cek X-SafeExamBrowser-RequestHash
```

Prinsip utama:
1. **Laptop tidak boleh tertinggal terkunci** (NFR-REL-01). Setiap perubahan pada Windows dicatat sebelum dilakukan dan selalu bisa dibalik.
2. **Halaman web tidak dipercaya.** Siakad/spada tidak punya akses ke fungsi aplikasi. Hanya UI lokal yang boleh memanggil Rust.
3. **Sebelum ujian, laptop selalu bisa dilepas.** Tombol dan fokus dikunci sejak layar awal, tapi "Keluar" bisa dipakai tanpa password. Tidak ada pengaturan Windows yang diubah sebelum config valid.
4. **Ringan secara default.** Tidak ada pekerjaan latar belakang kecuali pemantauan setiap beberapa detik.

---

## 2. Bagian-bagian program

Proyek berbentuk **Cargo workspace** dengan beberapa crate. Crate yang tidak bergantung pada Windows bisa dikembangkan dan dites di Linux.

| Crate | Tugas | Bergantung Windows? | Tes otomatis |
|---|---|---|---|
| `seb-config` | Membuka & membaca file `.seb` menjadi struktur data | Tidak | Ya (wajib) |
| `exam-key` | Menghitung Browser Exam Key dan header request | Tidak | Ya (wajib) |
| `url-policy` | Memutuskan alamat mana yang boleh dibuka | Tidak | Ya (wajib) |
| `lockdown` | Semua pengunci Windows + jurnal pemulihan | Ya (ada versi "noop" untuk Linux) | Sebagian + manual |
| `app` | Aplikasi Tauri: sesi ujian, browser, UI | Ya (berjalan terbatas di Linux) | Manual |

### 2.1 `seb-config`

Membuka file `.seb` (lihat [CONFIG-SEB.md](CONFIG-SEB.md)).

```
bytes .seb
  → gunzip
  → baca prefix 4 byte: plnd | pswd | pwcc | pkhs
  → (pswd/pwcc) RNCryptor v3: cek HMAC → AES-256-CBC
       pswd: password apa adanya
       pwcc: SHA-256 hex huruf kecil dari password
  → gunzip
  → parse plist XML
  → SebConfig (struktur bertipe) + PlistAsli (disimpan di memori untuk Config Key)
```

- Hanya mengenal pengaturan di PRD Lampiran A. Sisanya diabaikan, bukan error.
- Error jelas dan dibedakan (`SebError`): `Corrupt`, `UnknownPrefix`, `CertificateEncrypted`, `PasswordRequired`, `WrongPassword`, `UnsupportedCipherVersion`, `InvalidPlist`, `InvalidSetting`. Pesannya dalam Bahasa Indonesia.
- Password disimpan di tipe yang **dihapus dari memori** setelah dipakai (crate `zeroize`).
- Termasuk program kecil `seb-inspect` untuk tim IT: menampilkan isi `.seb` di terminal (pengganti `private/sebdec.py`).

### 2.2 `exam-key`

- **Browser Exam Key (BEK)** = `SHA-256(versi aplikasi ‖ build salt ‖ Config Key)`.
  - `build salt` disuntikkan saat build di GitHub Actions dari secret, tidak ada di kode sumber.
  - Catatan: BEK tetap bisa dibongkar dari file `.exe`. Ini batas yang sama dengan SEB asli (PRD risiko "membongkar aplikasi").
- **Header per request** ke spada: `X-SafeExamBrowser-RequestHash = hex(SHA-256(URL tanpa #fragment ‖ BEK))`. Moodle membandingkannya dengan daftar "Allowed browser exam keys".
- **Config Key** (FR-INT-04, prioritas C): hash dari plist config sesuai protokol SEB. Dibuat setelah Tahap 4 bila dibutuhkan.

### 2.3 `url-policy`

Satu fungsi utama: `izinkan(url) -> Keputusan { Boleh | Blokir(alasan) }`.

- Sumber aturan: `URLFilterEnable` dan `URLFilterRules` dari config (regex atau wildcard, sesuai `urlFilterRegex`).
- Jika filter di config **mati**, semua alamat HTTPS diizinkan (sama dengan SEB) dan dicatat di log sebagai peringatan. Rekomendasi untuk tim IT: aktifkan filter di config.
- Selalu diblokir apa pun config-nya: skema selain `https:` (kecuali `about:blank`), `file:`, `javascript:` di navigasi utama, dan alamat dengan sertifikat tidak valid (NFR-SEC-05).
- Dites dengan tabel kasus (alamat → keputusan yang diharapkan).

### 2.4 `lockdown`

Satu antarmuka (trait), dua implementasi:
- `WindowsLockdown`: implementasi asli.
- `NoopLockdown`: tidak melakukan apa-apa, untuk pengembangan UI di Linux.

| Modul | Fungsi | API Windows |
|---|---|---|
| `keyboard` | Blokir kombinasi tombol (FR-LCK-01) | `SetWindowsHookExW(WH_KEYBOARD_LL)` di thread tersendiri dengan message loop |
| `window` | Selalu di atas, sembunyikan taskbar (FR-LCK-02) | `SetWindowPos(HWND_TOPMOST)`, `ShowWindow(Shell_TrayWnd)` |
| `capture` | Anti screenshot (FR-LCK-03) | `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` |
| `processes` | Aplikasi terlarang (FR-LCK-04/11) | `CreateToolhelp32Snapshot` tiap 2–3 detik |
| `displays` | Jumlah monitor (FR-LCK-05) | `GetSystemMetrics(SM_CMONITORS)` + `WM_DISPLAYCHANGE` |
| `environment` | VM & remote (FR-LCK-06/07) | CPUID bit hypervisor, registry SMBIOS, `GetSystemMetrics(SM_REMOTESESSION)` |
| `policies` | Menu Ctrl+Alt+Del (FR-LCK-08) | Registry `HKCU\Software\Microsoft\Windows\CurrentVersion\Policies\System` (`DisableTaskMgr`, `DisableLockWorkstation`, `DisableChangePassword`) dan `...\Policies\Explorer` (`NoLogoff`) |
| `clipboard` | Clipboard (FR-LCK-09) | `EmptyClipboard`, `AddClipboardFormatListener` |
| `desktop` | Desktop terpisah (FR-LCK-10, opsional) | `CreateDesktopW`, `SwitchDesktop` |
| `journal` | Pemulihan (FR-EXT-02..05) | file JSON + registry `RunOnce` |

Aturan keras untuk modul `keyboard`: fungsi hook **harus selesai sangat cepat** dan tidak boleh menunggu apa pun. Windows mencabut hook yang lambat tanpa pemberitahuan. Karena itu ada pengecekan berkala bahwa hook masih terpasang.

### 2.5 `app` (Tauri)

```
app/
├── src-tauri/
│   ├── main.rs          titik masuk, argumen (--recover, --check, path .seb)
│   ├── session.rs       state machine sesi ujian
│   ├── browser.rs       pembuatan WebView2, event navigasi, jendela baru, header
│   ├── monitor.rs       loop pemantauan (proses, monitor, hook masih hidup)
│   ├── commands.rs      perintah yang boleh dipanggil UI lokal
│   └── logging.rs       log ringkas
└── ui/                  HTML/CSS/JS biasa (tanpa framework, supaya ringan)
    ├── password.html    kotak password masuk / keluar
    ├── blocked.html     layar kunci merah (aplikasi terlarang, monitor kedua)
    ├── toolbar.html     bilah alat: muat ulang, kembali, beranda, jam, baterai, keluar
    ├── check.html       cek kesiapan (FR-DIA-01)
    └── error.html       pesan error (config rusak, password salah, dll.)
```

---

## 3. Alur sesi ujian (state machine)

```
               klik file .seb
                     │
                     ▼
              ┌─────────────┐   file rusak / tidak dikenal
              │ BacaConfig  │──────────────────────────────┐
              └──────┬──────┘                              │
                     ▼                                     │
              ┌─────────────┐   password salah (ulang)     │
              │ MintaMasuk  │◄────────┐                    │
              └──────┬──────┘─────────┘                    │
                     ▼                                     │
              ┌─────────────┐   VM / RDP / monitor > batas │
              │  CekAwal    │──────────────────────────────┤
              └──────┬──────┘                              │
                     ▼                                     ▼
              ┌─────────────┐                        ┌───────────┐
              │  Mengunci   │  gagal → buka semua →  │  Error    │ → keluar
              └──────┬──────┘                        └───────────┘
                     ▼                                (tanpa kunci)
              ┌─────────────┐  aplikasi terlarang /  ┌───────────┐
              │   Ujian     │  monitor tambahan ───► │ Terblokir │
              │             │ ◄── sudah ditutup ──── │           │
              └──────┬──────┘                        └───────────┘
                     │ klik keluar / quitURL
                     ▼
              ┌─────────────┐   password salah → kembali ke Ujian
              │ MintaKeluar │
              └──────┬──────┘
                     ▼
              ┌─────────────┐
              │  MembukaKunci│ → hapus profil browser → hapus jurnal → selesai
              └─────────────┘
```

- Keadaan disimpan di satu tempat (`session.rs`). Bagian lain hanya mengirim event, tidak mengubah keadaan langsung.
- Sampai keadaan **Mengunci**, tidak ada satu pun pengaturan Windows yang diubah.
- Di **Mengunci**, setiap pengunci dipasang satu per satu. Jika satu gagal, semua yang sudah terpasang dibuka kembali, lalu masuk Error.
- Aplikasi terlarang di **CekAwal** ditangani sama seperti saat ujian: tampil layar kunci dengan daftar aplikasi yang harus ditutup.

---

## 4. Pemulihan (bagian paling penting)

Tujuan: NFR-REL-01, laptop tidak boleh tertinggal dalam keadaan berubah.

### 4.1 Jurnal

Lokasi: `%LOCALAPPDATA%\UsbExam\journal.json`

```json
{
  "versi": 1,
  "dibuat": "2026-12-22T08:00:00+07:00",
  "pid": 1234,
  "perubahan": [
    { "jenis": "registry", "kunci": "HKCU\\...\\Policies\\System", "nama": "DisableTaskMgr", "nilaiLama": null },
    { "jenis": "taskbar", "terlihatSebelumnya": true },
    { "jenis": "clipboard" }
  ]
}
```

Aturan:
1. **Tulis ke jurnal dulu, baru ubah Windows.** Jurnal ditulis atomik (tulis ke file sementara, lalu rename).
2. Saat membuka kunci, perubahan dibalik **dari yang terakhir ke yang pertama**, lalu jurnal dihapus.
3. Pembalikan harus aman diulang. Menjalankannya dua kali tidak merusak apa pun.

### 4.2 Kapan pemulihan berjalan

> Belum dibuat. Sejak 27 Desember 2026 menu Ctrl+Alt+Del dibiarkan, jadi tidak ada pengaturan Windows yang perlu dipulihkan. Bagian 4 berlaku lagi hanya jika nanti ada yang diubah.

| Kejadian | Yang memulihkan |
|---|---|
| Keluar normal | Keadaan MembukaKunci |
| Crash di Rust (panic) | Panic hook → pulihkan → keluar |
| Proses dimatikan / listrik mati | Saat USB Exam dibuka lagi: jurnal ditemukan → pulihkan dulu |
| Laptop restart tanpa membuka USB Exam | Entri `HKCU\...\RunOnce` yang menjalankan `usb-exam.exe --recover` saat login. Entri dipasang di awal **Mengunci** dan dihapus saat keluar normal. |
| Semua gagal | Tim IT menjalankan `usb-exam.exe --recover` secara manual (FR-EXT-05) |

Keyboard hook, jendela topmost, dan display affinity **otomatis hilang** saat proses mati, jadi tidak perlu dijurnal. Yang wajib dijurnal adalah hal yang **bertahan setelah proses mati**: registry, taskbar, desktop terpisah, dan clipboard.

---

## 5. Browser (WebView2 lewat Tauri)

### 5.1 Struktur jendela

Satu jendela layar penuh berisi dua webview:
- **Webview UI** (atas, tipis): `toolbar.html` dari file lokal aplikasi. Juga dipakai untuk layar password dan layar kunci (ditampilkan menutupi seluruh jendela).
- **Webview konten**: siakad, Google, spada.

> Fitur multi-webview di Tauri v2 masih berstatus `unstable`. Cadangannya: bilah alat sebagai jendela kecil terpisah yang ditempel di atas. Diputuskan di Tahap 1.

### 5.2 Pemisahan keamanan

- **Hanya webview UI** yang diberi izin memanggil perintah Rust (Tauri *capabilities*).
- **Webview konten tidak punya izin IPC sama sekali.** Halaman siakad/spada tidak bisa memanggil fungsi aplikasi, walaupun ada script jahat.
- UI lokal memakai Content Security Policy ketat (tanpa script dari luar).
- Devtools dimatikan di build rilis.

### 5.3 Event yang ditangani

Sebagian lewat API Tauri, sebagian langsung ke WebView2 (`with_webview` + crate `webview2-com`).

| Event | Tindakan |
|---|---|
| Navigasi dimulai | Tanya `url-policy`. Diblokir → batalkan + tampilkan pesan. |
| Permintaan jendela baru (`target=_blank`, `window.open`) | Batalkan, lalu buka alamatnya di webview konten yang sama (FR-BRW-02) |
| Request ke spada (`WebResourceRequested`) | Tambah header `X-SafeExamBrowser-RequestHash` (FR-INT-01) |
| Unduhan dimulai | Batalkan (FR-BRW-06) |
| Menu konteks | Matikan (sesuai `enableRightMouse`) |
| Navigasi gagal / offline | Tampilkan pesan + coba ulang otomatis (FR-BRW-10) |
| Alamat = `quitURL` | Masuk MintaKeluar (FR-EXT-06) |

> Perlu dibuktikan di Tahap 1/4: apakah header bisa ditambahkan pada request halaman utama (bukan hanya gambar/script) lewat `WebResourceRequested`.

### 5.4 Pengaturan WebView2 untuk laptop lemah

- Folder data browser di folder sementara, dihapus saat mulai dan keluar (FR-BRW-07).
- Argumen tambahan: batasi jumlah proses renderer, matikan fitur latar belakang yang tidak perlu. Daftar pasti dipilih dari hasil pengukuran Tahap 1, bukan ditebak.
- User agent: default WebView2. Diubah **hanya jika** login Google menolak (Tahap 1).

---

## 6. Thread dan pembagian kerja

| Thread | Isi | Catatan |
|---|---|---|
| Utama (event loop Tauri) | Jendela, webview, state machine | Tidak boleh ada kerja berat |
| Keyboard hook | Message loop khusus hook | Callback harus instan |
| Monitor | Timer 2–3 detik: proses, monitor, hook masih hidup | Kirim event ke thread utama lewat channel |

Komunikasi antar thread hanya lewat **channel/event**, tanpa data bersama yang dikunci (lock), supaya tidak ada deadlock.

---

## 7. Log

- Crate `tracing`, ditulis ke `%LOCALAPPDATA%\UsbExam\logs\`, maksimal beberapa file kecil (diputar).
- Level default `info`: perubahan keadaan, pengunci dipasang/dilepas, alamat diblokir (hanya domain), error.
- **Tidak boleh dicatat:** password, isi halaman, cookie, alamat lengkap dengan parameter, nama pengguna (NFR-PRV-03).
- Ditulis dengan buffer, tidak di-flush terus-menerus (NFR-PRF-05).

---

## 8. Struktur repo

```
usb-exam/
├── Cargo.toml              workspace
├── crates/
│   ├── seb-config/         + src/bin/seb-inspect.rs
│   ├── exam-key/
│   ├── url-policy/
│   └── lockdown/
├── app/
│   ├── src-tauri/
│   └── ui/
├── tests/
│   └── fixtures/           file .seb CONTOH buatan sendiri (bukan config ujian asli)
├── docs/
├── private/                tidak masuk git
└── .github/workflows/
    ├── ci.yml              tes crate di Linux + Windows, build app di Windows
    └── release.yml         build x64 (+ ARM64), tanda tangan SignPath, rilis
```

---

## 9. Build, pengembangan, dan rilis

| Kegiatan | Di mana |
|---|---|
| Menulis kode, tes `seb-config` / `exam-key` / `url-policy` | Linux (komputer ini) |
| Mencoba UI dengan `NoopLockdown` | Linux (WebKitGTK; tampilan bisa sedikit beda dari WebView2) |
| Build `.exe` Windows | GitHub Actions (runner Windows) |
| Mencoba pengunci & ukur kinerja | Laptop Windows uji (manual) |
| Tanda tangan & rilis | GitHub Actions + SignPath |

Versi mengikuti SemVer (`0.1.0`, `0.2.0`, ...). Setiap rilis mencatat BEK-nya untuk ditempel admin di Moodle.

---

## 10. Pengujian

| Jenis | Isi |
|---|---|
| Unit (otomatis) | `seb-config`: semua prefix, password benar/salah, file rusak, config dari SEB Windows/macOS/iOS. `exam-key`: nilai hash terhadap contoh yang diketahui. `url-policy`: tabel kasus alamat. |
| Integrasi (otomatis, Windows CI) | Jurnal: tulis → pulihkan → cek registry kembali seperti semula. |
| Manual — fungsi | Checklist per kebutuhan FR di PRD, di setiap laptop uji. |
| Manual — "curang" | Tim IT mencoba: Alt+Tab, screenshot, AnyDesk, monitor kedua, VM, buka kuis dari Chrome. |
| Manual — crash | Matikan proses lewat Task Manager (sebelum dikunci), cabut listrik, restart paksa → cek semua pengaturan Windows pulih. |
| Kinerja | Ukur RAM, waktu buka, CPU diam vs SEB di Win 11 4 GB HDD (NFR-PRF). |

File `.seb` asli ujian **tidak boleh** dipakai sebagai fixture tes karena repo publik. Fixture dibuat sendiri dengan password contoh.

---

## 11. Keputusan desain

| No | Keputusan | Alasan | Alternatif yang ditolak |
|---|---|---|---|
| K1 | Tauri v2 + WebView2 | Tidak membawa Chromium sendiri; ada installer & updater | CEF (berat seperti SEB), Electron/NativePHP (berat) |
| K2 | Membaca `.seb` asli | Satu config untuk Windows & Mac; alur IT tidak berubah | Format config sendiri |
| K3 | Webview konten tanpa izin IPC | Halaman web tidak dipercaya | Satu webview untuk semua |
| K4 | Jurnal "catat dulu, baru ubah" + RunOnce | Laptop tidak boleh tertinggal terkunci | Mengandalkan keluar normal saja |
| K5 | Installer per pengguna, tanpa admin, tanpa service Windows | Mahasiswa pasang sendiri; lebih sedikit yang bisa rusak | Service Windows seperti SEB (butuh admin) |
| K6 | UI lokal HTML/JS tanpa framework | Ringan; mudah dirawat programmer web | React/Vue (lebih berat, butuh build tambahan) |
| K7 | Crate terpisah untuk logika murni | Bisa dites otomatis di Linux | Semua kode dalam satu crate |

Konsekuensi K5: pengaturan yang butuh hak admin (mis. `HideFastUserSwitching` di HKLM) **tidak** dipakai.

---

## 12. Hal teknis yang harus dibuktikan

| No | Pertanyaan | Dibuktikan di | Jika gagal |
|---|---|---|---|
| T1 | Login Google berhasil di WebView2 | Tahap 1 (pertama) | Coba ubah user agent; jika tetap gagal → evaluasi ulang proyek |
| T2 | Multi-webview Tauri stabil | Tahap 1 | Bilah alat sebagai jendela terpisah |
| T3 | Penghematan RAM sesuai target | Tahap 1 | Gerbang keputusan PRD |
| T4 | Header bisa ditambahkan ke request halaman utama | Tahap 1 (percobaan kecil), Tahap 4 | Cari cara lain (mis. JS API SEB yang dipakai Moodle) |
| T5 | WebView2 stabil di desktop terpisah | Tahap 3 | FR-LCK-10 dilewati |
| T6 | Kebijakan HKCU berlaku tanpa logout | Tahap 3 | Cari kunci registry lain atau terima keterbatasan |
| T7 | Antivirus umum tidak memblokir keyboard hook | Tahap 2 & 5 | Code signing, lapor false positive |
