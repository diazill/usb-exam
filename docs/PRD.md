# PRD — USB Exam

| | |
|---|---|
| Produk | USB Exam (nama sementara) |
| Jenis dokumen | Product Requirements Document |
| Versi | 0.1 (draf) |
| Tanggal | 22 Desember 2026 |
| Pemilik | Tim IT kampus |
| Status | Menunggu tinjauan tim IT |

---

## 1. Ringkasan

USB Exam adalah **browser ujian untuk Windows** yang menggantikan Safe Exam Browser (SEB) di laptop mahasiswa. Tujuannya sama dengan SEB, yaitu mengunci laptop selama ujian CBT, tetapi **lebih ringan** sehingga lancar di laptop RAM 4 GB dengan HDD.

USB Exam membaca **file config `.seb` yang sama** dengan SEB, sehingga:
- Tim IT tetap membuat config dengan SEB Config Tool seperti biasa.
- Mahasiswa pengguna Mac tetap memakai SEB asli.
- Alur ujian (siakad → CBT → spada) tidak berubah.

## 2. Latar belakang dan masalah

1. SEB versi Windows membawa mesin Chromium sendiri (CefSharp), sehingga berat di laptop low-end. Pada ujian sebelumnya banyak laptop terasa lambat.
2. Pengecekan browser ujian dari sisi server (Browser Exam Key) perlu bisa diaktifkan untuk semua platform, termasuk browser baru ini.
3. Config saat ini membuka link di **jendela baru**, sehingga siakad dan spada termuat bersamaan dan memakai memori dua kali.

## 3. Tujuan

| ID | Tujuan |
|---|---|
| G1 | Ujian berjalan lancar di laptop Windows RAM 4 GB + HDD |
| G2 | Tingkat penguncian setara dengan config SEB yang dipakai sekarang |
| G3 | Kompatibel dengan file `.seb` dan alur ujian yang sudah ada |
| G4 | Mahasiswa bisa memasang sendiri tanpa bantuan IT |
| G5 | Spada bisa memastikan kuis hanya dibuka dari browser ujian resmi |
| G6 | Mudah dirawat oleh tim IT kampus |

## 4. Bukan tujuan (di luar cakupan)

- Versi **macOS**, Linux, Android, iOS, ChromeOS. Mac tetap memakai SEB asli.
- Windows 7 dan laptop RAM 2 GB.
- Proctoring kamera/mikrofon, rekam layar, AI proctoring.
- Integrasi Zoom/Jitsi.
- SEB Server.
- Mengubah siakad (milik vendor).
- Menjamin keamanan 100% terhadap mahasiswa yang membongkar aplikasi. Pengawas ruangan tetap diperlukan.

## 5. Pengguna

| Peran | Kebutuhan |
|---|---|
| **Mahasiswa** | Memasang aplikasi sendiri, ujian lancar di laptop pribadi, tidak bingung |
| **Pengawas** | Membuka config dengan password masuk, membantu keluar dengan password keluar, mengenali layar terkunci/peringatan |
| **Tim IT (admin)** | Membuat config `.seb`, mengatur kuis di spada, merilis versi baru, menangani laporan masalah |

## 6. Alur pengguna

### 6.1 Instalasi (sekali, oleh mahasiswa)
1. Unduh installer dari tautan resmi kampus.
2. Jalankan installer (tanpa hak admin, per pengguna).
3. Installer memasang WebView2 Runtime jika belum ada.
4. Installer mendaftarkan USB Exam sebagai pembuka file `.seb`.
5. Jika SEB asli terdeteksi, tampilkan pemberitahuan.

### 6.2 Ujian
```
1. Pengawas membuka file config hari itu → ketik password MASUK
2. USB Exam mengunci laptop → siakad terbuka layar penuh
3. Mahasiswa login siakad (akun Google kampus) → cek lunas & absensi
4. Menu CBT → pilih mata kuliah → spada terbuka di jendela yang sama
5. Login spada → pilih ujian → pengawas mengetik passcode soal (fitur Moodle)
6. Mengerjakan ujian
7. Selesai → ketik password KELUAR → laptop kembali normal
```

### 6.3 Kondisi khusus
- **Aplikasi terlarang terdeteksi** → layar terkunci dengan pesan nama aplikasinya → mahasiswa menutup aplikasi → layar terbuka kembali.
- **Monitor kedua tersambung** → layar terkunci sampai dilepas.
- **Koneksi putus** → halaman menampilkan pesan dan mencoba memuat ulang.
- **Aplikasi crash / laptop mati** → saat USB Exam dibuka lagi atau saat login Windows berikutnya, semua pengaturan Windows dipulihkan.

## 7. Kebutuhan fungsional

Prioritas: **M** = wajib, **S** = sebaiknya ada, **C** = boleh ditunda.

### 7.1 Config
| ID | Kebutuhan | Prioritas |
|---|---|---|
| FR-CFG-01 | Membuka file `.seb` dengan prefix `plnd`, `pswd`, dan `pwcc` | M |
| FR-CFG-02 | Meminta password untuk config terenkripsi; password salah ditolak dengan pesan jelas | M |
| FR-CFG-03 | Membaca pengaturan yang relevan (lihat lampiran A); pengaturan lain diabaikan dengan aman | M |
| FR-CFG-04 | Menolak config rusak atau tidak dikenal dengan pesan jelas, tanpa mengunci laptop | M |
| FR-CFG-05 | Hanya satu USB Exam berjalan dalam satu waktu | M |
| FR-CFG-06 | Membuka config dengan prefix `pkhs` (sertifikat) | C |

### 7.2 Browser
| ID | Kebutuhan | Prioritas |
|---|---|---|
| FR-BRW-01 | Membuka `startURL` dalam jendela layar penuh tanpa kolom alamat | M |
| FR-BRW-02 | Semua link/script yang meminta jendela baru dibuka di **jendela yang sama** | M |
| FR-BRW-03 | Hanya alamat yang diizinkan (siakad, spada, login Google, alamat pendukung); alamat lain diblokir dengan pesan | M |
| FR-BRW-04 | Login Google (akun kampus) berhasil | M |
| FR-BRW-05 | Tombol muat ulang, kembali, dan ke halaman awal di bilah kecil | M |
| FR-BRW-06 | Klik kanan, devtools (F12), print, dan unduhan dimatikan | M |
| FR-BRW-07 | Profil browser sementara; cookie & cache dihapus saat mulai dan keluar | M |
| FR-BRW-08 | Indikator jam, baterai, dan status jaringan | S |
| FR-BRW-09 | Zoom halaman (Ctrl + / Ctrl −) | S |
| FR-BRW-10 | Pesan ramah saat koneksi putus + muat ulang otomatis | S |

### 7.3 Pengunci Windows
| ID | Kebutuhan | Prioritas |
|---|---|---|
| FR-LCK-01 | Blokir Alt+Tab, Win, Alt+F4, Ctrl+Esc, Alt+Esc, Esc, F1–F12, PrintScreen sesuai config | M |
| FR-LCK-02 | Jendela selalu di atas, taskbar disembunyikan | M |
| FR-LCK-03 | Jendela tidak bisa di-screenshot atau direkam aplikasi lain | M |
| FR-LCK-04 | Deteksi aplikasi terlarang (dari `prohibitedProcesses`) dan kunci layar sampai ditutup | M |
| FR-LCK-05 | Tolak jika lebih dari jumlah monitor yang diizinkan | M |
| FR-LCK-06 | Tolak jika berjalan di mesin virtual (sesuai `allowVirtualMachine`) | M |
| FR-LCK-07 | Tolak jika sesi Windows di-remote (RDP) | M |
| FR-LCK-08 | ~~Matikan menu Ctrl+Alt+Del~~ Dibatalkan 27 Des 2026: menu dibiarkan untuk menolong laptop macet. Gantinya, ujian yang ditutup paksa ditahan saat dibuka lagi sampai pengawas mengizinkan | M |
| FR-LCK-09 | Clipboard: dikosongkan saat mulai; isi dari aplikasi luar tidak bisa ditempel | S |
| FR-LCK-10 | Desktop Windows terpisah (`createNewDesktop`) | C (tergantung hasil uji) |
| FR-LCK-11 | Deteksi aplikasi remote/screen sharing yang berjalan (AnyDesk, TeamViewer, dll.) | M (bagian dari FR-LCK-04) |

### 7.4 Keluar dan pemulihan
| ID | Kebutuhan | Prioritas |
|---|---|---|
| FR-EXT-01 | Keluar hanya dengan password keluar (cocok dengan `hashedQuitPassword`) | M |
| FR-EXT-02 | Semua perubahan pengaturan Windows **dicatat sebelum diubah** | M |
| FR-EXT-03 | Semua perubahan dipulihkan saat keluar normal | M |
| FR-EXT-04 | Pemulihan otomatis setelah crash/mati listrik (saat aplikasi dibuka lagi atau saat login Windows) | M |
| FR-EXT-05 | Alat pemulihan darurat yang bisa dijalankan manual oleh IT | M |
| FR-EXT-06 | Keluar lewat link `quitURL` dari spada | S |

### 7.5 Integrasi spada
| ID | Kebutuhan | Prioritas |
|---|---|---|
| FR-INT-01 | Mengirim header `X-SafeExamBrowser-RequestHash` (SHA-256 dari URL + Browser Exam Key) ke spada | M |
| FR-INT-02 | Browser Exam Key bisa dilihat oleh admin untuk ditempel di pengaturan kuis Moodle | M |
| FR-INT-03 | Mendukung JavaScript API SEB yang dipakai Moodle versi baru (jika diperlukan) | S |
| FR-INT-04 | Config Key (`X-SafeExamBrowser-ConfigKeyHash`) sesuai protokol SEB | C |

### 7.6 Instalasi dan pembaruan
| ID | Kebutuhan | Prioritas |
|---|---|---|
| FR-INS-01 | Installer per pengguna, tanpa hak admin | M |
| FR-INS-02 | Memasang WebView2 Runtime jika belum ada | M |
| FR-INS-03 | Mendaftarkan asosiasi file `.seb` | M |
| FR-INS-04 | Semua file ditandatangani digital (SignPath) | M |
| FR-INS-05 | Pembaruan otomatis yang ditandatangani (tidak berjalan saat ujian) | S |
| FR-INS-06 | Uninstall bersih | M |
| FR-INS-07 | Deteksi SEB asli dan beri pemberitahuan | S |

### 7.7 Diagnostik
| ID | Kebutuhan | Prioritas |
|---|---|---|
| FR-DIA-01 | Halaman "Cek kesiapan" sebelum ujian: versi Windows, WebView2, RAM, monitor, VM, aplikasi terlarang, akses siakad & spada | S |
| FR-DIA-02 | Log ringkas (tanpa data pribadi) yang bisa dikirim ke IT saat ada masalah | S |

### 7.8 Panel admin (opsional, fase berikutnya)

Aplikasi web di server kampus untuk tim IT. **Belum masuk tahapan 1–6**; mulai dibutuhkan sekitar Tahap 5.
Teknologi diputuskan nanti: framework web Rust (mis. Loco) atau Laravel PHP.

| ID | Kebutuhan | Prioritas |
|---|---|---|
| FR-PNL-01 | Halaman unduh installer untuk mahasiswa | C |
| FR-PNL-02 | Server pembaruan otomatis (manifest versi + file bertanda tangan) | C |
| FR-PNL-03 | Kelola jadwal ujian & password masuk/keluar per hari, menggantikan tabel Excel | C |
| FR-PNL-04 | Melihat Browser Exam Key per versi aplikasi | C |
| FR-PNL-05 | Menerima laporan diagnostik yang dikirim mahasiswa secara sukarela | C |
| FR-PNL-06 | Pemantauan ujian langsung (siapa sedang ujian, peringatan pelanggaran) | C — **mengubah NFR-PRV-01**, perlu persetujuan kampus |

## 8. Kebutuhan non-fungsional

### 8.1 Kinerja (diukur di Win 11, RAM 4 GB, HDD)
| ID | Kebutuhan | Target |
|---|---|---|
| NFR-PRF-01 | Ukuran aplikasi (tanpa WebView2 Runtime) | < 15 MB |
| NFR-PRF-02 | Waktu dari klik config sampai siakad tampil (tanpa jaringan lambat) | < 5 detik |
| NFR-PRF-03 | Total RAM USB Exam + WebView2 saat kuis spada terbuka | ≤ 60% dari SEB pada kondisi sama* |
| NFR-PRF-04 | CPU saat diam (tidak ada interaksi) | < 3% rata-rata |
| NFR-PRF-05 | Akses disk saat diam | minimal (tanpa log terus-menerus) |

\*Angka pembanding SEB diukur di Tahap 1. Target dapat direvisi setelah pengukuran.

### 8.2 Kompatibilitas
| ID | Kebutuhan |
|---|---|
| NFR-CMP-01 | Windows 10 22H2 dan Windows 11 (x64); ARM64 opsional |
| NFR-CMP-02 | RAM minimal 4 GB |
| NFR-CMP-03 | File `.seb` dari SEB Config Tool versi Windows, macOS, dan iOS |
| NFR-CMP-04 | Moodle 4.5+ (spada) |
| NFR-CMP-05 | Tidak bentrok dengan antivirus umum (Windows Defender, Avast, AVG, dll.) |

### 8.3 Keamanan
| ID | Kebutuhan |
|---|---|
| NFR-SEC-01 | Password tidak pernah disimpan atau dicatat dalam bentuk asli |
| NFR-SEC-02 | Config yang sudah dibuka tidak ditulis ke disk |
| NFR-SEC-03 | Tidak ada cara melewati pengunci yang tidak terdokumentasi. Pengecualian resmi: sandi BAASI dan panel admin, keduanya dengan password dan dicatat di log ([KEAMANAN.md](KEAMANAN.md)) |
| NFR-SEC-04 | Kode open source; keamanan tidak bergantung pada kode yang dirahasiakan |
| NFR-SEC-05 | Hanya HTTPS dengan sertifikat valid; tidak ada opsi mengabaikan sertifikat |

### 8.4 Keandalan
| ID | Kebutuhan |
|---|---|
| NFR-REL-01 | Laptop **tidak boleh** tertinggal dalam keadaan terkunci atau dengan pengaturan Windows berubah, dalam kondisi apa pun |
| NFR-REL-02 | Crash di bagian browser tidak membuat laptop terkunci permanen |
| NFR-REL-03 | Jawaban ujian aman saat koneksi putus sebentar (mengandalkan autosave Moodle; browser tidak menutup halaman) |

### 8.5 Privasi
| ID | Kebutuhan |
|---|---|
| NFR-PRV-01 | Tidak mengirim data apa pun ke server selain siakad, spada, dan Google login. Pemeriksaan versi baru menghubungi GitHub tanpa data mahasiswa |
| NFR-PRV-02 | Daftar proses hanya dicek di laptop, tidak dikirim ke mana pun |
| NFR-PRV-03 | Log tidak berisi password, isi halaman, atau data pribadi |

### 8.6 Kemudahan
| ID | Kebutuhan |
|---|---|
| NFR-UX-01 | Semua pesan dalam Bahasa Indonesia yang mudah dipahami |
| NFR-UX-02 | Panduan instalasi bergambar untuk mahasiswa |
| NFR-UX-03 | Panduan singkat untuk pengawas (1 halaman) |

### 8.7 Perawatan
| ID | Kebutuhan |
|---|---|
| NFR-MNT-01 | Build dan rilis otomatis lewat GitHub Actions |
| NFR-MNT-02 | Bagian pembaca config dan perhitungan kunci punya tes otomatis |
| NFR-MNT-03 | Dokumentasi arsitektur dan cara rilis untuk tim IT |
| NFR-MNT-04 | Lisensi open source: MIT (diputuskan 28 Des 2026) |

## 9. Ukuran keberhasilan

| Ukuran | Target |
|---|---|
| Kelancaran di laptop 4 GB HDD | Tidak ada keluhan "lemot" yang disebabkan browser pada ujian percobaan |
| Penghematan RAM | Sesuai NFR-PRF-03 |
| Keberhasilan instalasi mandiri | ≥ 95% mahasiswa berhasil tanpa bantuan IT |
| Kegagalan saat ujian | 0 laptop terkunci permanen; < 2% perlu restart aplikasi |
| Keamanan | Kuis menolak browser biasa; tim IT gagal mencurangi di uji internal |

## 10. Tahapan rilis

| Tahap | Isi | Kebutuhan yang dipenuhi | Gerbang keputusan |
|---|---|---|---|
| 1. Pondasi + uji coba | Kerangka proyek, pembaca config, browser, password masuk/keluar | FR-CFG-01..05, FR-BRW-01..07, FR-EXT-01 | **Login Google berhasil** & RAM sesuai target → lanjut |
| 2. Pengunci dasar | Tombol, screenshot, aplikasi terlarang, monitor, VM, RDP | FR-LCK-01..07, 11 | Uji "curang" internal lulus |
| 3. Pengunci lanjutan | Peringatan tutup paksa, clipboard, desktop terpisah. Pemulihan (FR-EXT-02..05) hanya perlu jika nanti ada pengaturan Windows yang diubah | FR-LCK-08..10 | Tutup paksa selalu memunculkan peringatan |
| 4. Integrasi spada (**ditunda** 28 Des 2026, lihat RENCANA 6E) | Browser Exam Key, quitURL | FR-INT-01..03, FR-EXT-06 | Kuis menolak Chrome, menerima USB Exam & SEB Mac |
| 5. Distribusi | Installer, updater, diagnostik, panduan | FR-INS-* (kecuali FR-INS-04), FR-DIA-*, NFR-UX-* | Instalasi mandiri berhasil di semua laptop uji |
| 6. Uji coba ujian | Satu kelas | — | Ukuran keberhasilan (bagian 9) tercapai |
| 7. Tanda tangan & rilis resmi | Lisensi open source, code signing (SignPath, cadangan Certum) | FR-INS-04 | Installer bertanda tangan sah di semua laptop uji |

## 11. Asumsi

1. Laptop mahasiswa Windows memakai Windows 10 22H2 atau Windows 11.
2. Mahasiswa punya hak memasang aplikasi di laptopnya sendiri.
3. Login Google kampus bisa berjalan di WebView2 (**harus dibuktikan di Tahap 1**).
4. Siakad dan spada berjalan normal di mesin Edge (WebView2).
5. Spada dikelola tim IT kampus dan bisa diatur untuk mengecek Browser Exam Key.
6. Sertifikat HTTPS spada diperbarui dan dijaga tetap valid.

## 12. Ketergantungan

| Ketergantungan | Pemilik |
|---|---|
| Sertifikat HTTPS spada | Bagian infrastruktur/server kampus |
| Pengaturan kuis & SEB di spada | Tim IT (admin Moodle) |
| Link CBT di siakad | Vendor siakad |
| Code signing | SignPath Foundation |
| Repo publik + GitHub Actions | Tim IT |
| Laptop uji (Win 11 4 GB HDD, Win 10, Mac) | Kampus |

## 13. Risiko

| Risiko | Dampak | Penanganan |
|---|---|---|
| Google menolak login di WebView2 | Tinggi | Diuji pertama di Tahap 1; alternatif: pengaturan user agent; jika gagal, evaluasi ulang |
| Pemulihan pengaturan Windows gagal | Tinggi | Catat sebelum ubah, pemulihan saat login Windows, alat darurat, uji crash ketat |
| Antivirus menganggap virus | Sedang | Code signing, lapor false positive ke vendor antivirus |
| WebView2 tidak stabil di desktop terpisah | Sedang | Fitur dijadikan opsional (C) |
| Penghematan RAM kecil | Sedang | Gerbang keputusan Tahap 1 |
| Mahasiswa membongkar aplikasi | Sedang | Open source tanpa rahasia di kode; kunci diganti per ujian; pengawas |
| Tim kekurangan pengalaman Rust | Sedang | Dokumentasi, struktur kode sederhana, tes otomatis |
| SignPath menolak/lama | Rendah–sedang | Sementara rilis tanpa tanda tangan + panduan SmartScreen |

## 14. Pertanyaan terbuka

- [ ] Nama aplikasi final
- [x] Lisensi: MIT, hak cipta atas nama pribadi pengembang (diazill), 28 Des 2026. Lihat [LICENSE](../LICENSE)
- [ ] Siapa saja anggota tim pengembang
- [ ] Batas minimal Windows 10 22H2 disetujui?
- [ ] Domain email mahasiswa pasti (untuk daftar alamat Google yang diizinkan)
- [ ] Alamat lain yang dipakai siakad/spada (CDN, gambar, font) — dicek di Tahap 1
- [ ] Apakah satu Browser Exam Key per versi aplikasi cukup, atau perlu per ujian
- [ ] Siapa yang menyetujui PRD ini
- [ ] Panel admin (7.8): dibuat atau tidak, dan pakai framework web Rust atau Laravel PHP — diputuskan sebelum Tahap 5

---

## Lampiran A — Pengaturan `.seb` yang didukung

| Kunci | Dipakai untuk |
|---|---|
| `startURL` | Halaman awal |
| `URLFilterEnable`, `URLFilterRules` | Daftar alamat yang diizinkan/diblokir |
| `newBrowserWindowByLinkPolicy`, `newBrowserWindowByScriptPolicy` | Diabaikan; selalu jendela yang sama |
| `browserWindowAllowAddressBar` | Selalu tanpa kolom alamat |
| `allowDownUploads`, `allowDownloads`, `allowPrint` | Unduhan & print |
| `enableRightMouse` | Klik kanan |
| `allowDeveloperConsole` | Devtools |
| `enableZoomPage`, `enableZoomText` | Zoom |
| `showReloadButton`, `showBackToStartButton`, `showTime` | Bilah alat |
| `examSessionClearCookiesOnStart`, `examSessionClearCookiesOnEnd`, `removeBrowserProfile` | Profil sementara |
| `enableAltTab`, `enableAltF4`, `enableAltEsc`, `enableCtrlEsc`, `enableEsc`, `enableF1`..`enableF12`, `enablePrintScreen`, `enableStartMenu` | Blokir tombol |
| `allowScreenCapture`, `allowWindowCapture`, `blockScreenShotsLegacy` | Anti screenshot |
| `prohibitedProcesses` (entri Windows yang aktif) | Aplikasi terlarang |
| `monitorProcesses`, `terminateProcesses` | Perilaku pemantauan |
| `allowedDisplaysMaxNumber` | Jumlah monitor |
| `allowVirtualMachine` | Mesin virtual |
| `insideSebEnableStartTaskManager`, `insideSebEnableLockThisComputer`, `insideSebEnableLogOff`, `insideSebEnableChangeAPassword`, `insideSebEnableSwitchUser`, `insideSebEnableShutDown` | Menu Ctrl+Alt+Del |
| `enablePrivateClipboard` | Clipboard |
| `createNewDesktop` | Desktop terpisah |
| `hashedQuitPassword`, `allowQuit`, `quitURL`, `quitURLConfirm` | Keluar |
| `sendBrowserExamKey`, `browserExamKey` | Integrasi spada |
| `browserUserAgent*` | User agent (jika perlu untuk login Google) |

Pengaturan lain (Zoom, Jitsi, proctoring, iOS, macOS, SEB Server) diabaikan.

## Lampiran B — Dokumen terkait

- [ARSITEKTUR.md](ARSITEKTUR.md) — gambar teknis
- [RENCANA.md](RENCANA.md) — rencana teknis dan tahapan
- Daftar pekerjaan di luar aplikasi (internal tim IT, tidak disertakan di repo)
- [CONFIG-SEB.md](CONFIG-SEB.md) — format file `.seb`
