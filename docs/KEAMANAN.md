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
4. **Sebelum ujian, laptop selalu bisa dilepas.** Tombol dan jendela dikunci sejak layar awal tampil, tapi "Keluar" bisa dipakai tanpa password sampai config dibuka. Setelah password masuk benar, aturan dari config yang berlaku.

## 2. Lapisan

| Lapis | Isi | Di mana | Tahap |
|---|---|---|---|
| 1. Server | Passcode soal diketik pengawas, batasi jaringan ruang ujian, satu sesi per akun. Kunci browser (spada hanya menerima USB Exam) ditunda | Moodle (+ aplikasi untuk kunci browser) | Moodle: sekarang; kunci browser: 4 (ditunda) |
| 2. Penguncian Windows | Tombol, jendela di atas, anti tangkap layar, aplikasi terlarang, layar, mesin virtual, remote | Aplikasi | **2** |
| 3. Browser | Klik kanan, DevTools, cetak, copy-paste, simpan password, seret file | Aplikasi | 2–3 |
| 4. Anti-bongkar | Code signing, cek file sendiri, deteksi debugger, blokir DLL asing | Aplikasi | 5 |
| 5. Password config | Password masuk/keluar minimal 12 karakter acak | Pembuat config | — |
| 6. Uji keamanan | Uji otomatis + daftar uji "coba bobol" | Repo + laptop uji | setiap tahap |

## 3. Tahap 2: penguncian Windows

Kode: crate `lockdown` dan `app/src-tauri/src/guard.rs`.

| Fitur | Cara | Catatan |
|---|---|---|
| Blokir tombol (FR-LCK-01) | Hook keyboard tingkat rendah, dipasang ulang setiap 2 detik (Windows mencabut hook diam-diam jika laptop sibuk). Jika tidak bisa dipasang, ujian dikunci. Berlaku untuk semua keyboard, termasuk keyboard USB | Alt+Tab, Alt+Esc, Ctrl+Esc, Ctrl+Shift+Esc, tombol Windows, tombol menu, PrintScreen, F1–F12, Esc, Alt+F4, sesuai config. Windows+L ikut tertahan karena tombol Windows-nya ditahan (dicoba di PC Windows 11, 27 Desember 2026; perlu dicek di laptop uji lain), kecuali config mengizinkan tombol Windows (`enableStartMenu`). Ctrl+Alt+Del sengaja dibiarkan (lihat 3b). |
| Jendela selalu di atas (FR-LCK-02) | Layar penuh + *always on top*. Jika jendela lain sampai ke depan (mis. Alt+Tab lolos), fokus langsung diambil kembali; pemantau juga memeriksa setiap 2 detik. Memakai `AttachThreadInput` + `SetForegroundWindow`, **bukan** `set_focus` Tauri: itu menekan Alt palsu sehingga klik tombol tidak bekerja (ditemukan saat uji) | Taskbar tertutup jendela layar penuh. Menyembunyikan taskbar secara permanen menunggu jurnal pemulihan (Tahap 3). |
| Anti tangkap layar (FR-LCK-03) | `SetWindowDisplayAffinity`, hasilnya dibaca kembali dan diperiksa setiap 2 detik (`set_content_protected` Tauri tidak melaporkan kegagalan) | Screenshot/rekam layar/aplikasi meeting tidak melihat isi jendela. Jika Windows menolak, ujian dikunci. |
| Aplikasi terlarang (FR-LCK-04, 11) | Daftar proses setiap 2 detik | Daftar = `prohibitedProcesses` di config **+ daftar bawaan** aplikasi remote (AnyDesk, RustDesk, UltraViewer, TeamViewer, Parsec, VNC, spacedesk, dll.). Dikenali dari nama file **dan** identitas di dalam file (`OriginalFilename`, `ProductName`, `FileDescription`), jadi `AnyDesk.exe` yang diganti nama tetap terdeteksi. Tidak tertangkap: file yang identitasnya ikut diubah, atau aplikasi tanpa identitas (mis. TeamViewer QuickSupport) yang diganti nama. Ada tombol "Tutup aplikasi". |
| Layar (FR-LCK-05) | `QueryDisplayConfig` (jalur tampilan aktif) | Mode Duplicate tetap terhitung 2 layar. Ada tombol "Pakai layar laptop saja" (= Windows+P → PC screen only). |
| Mesin virtual (FR-LCK-06) | Vendor hypervisor (CPUID) + data BIOS | Bit hypervisor saja **tidak** dipakai, karena Windows 11 dengan VBS/Memory integrity juga menyalakannya. |
| Remote Desktop (FR-LCK-07) | `SM_REMOTESESSION`, `SM_REMOTECONTROL` | |
| Wi-Fi dari dalam aplikasi | Native Wi-Fi API (`WlanGetAvailableNetworkList`, `WlanConnect`) | Hanya jika config `allowWlan` = ya. Ikon Wi-Fi di bilah atas membuka panel di sisi kanan (seperti SEB); halaman ujian tetap terlihat di kiri. Daftar jaringan, sambung, password Wi-Fi (WPA/WPA2/WPA3-Personal). Jaringan enterprise harus sudah pernah disambungkan lewat Windows. Panel memakai webview tersendiri (`wifi`) yang hanya boleh memanggil perintah Wi-Fi. |

Selama ada pelanggaran, halaman ujian **disembunyikan** dan layar kunci tampil. Ujian lanjut sendiri setelah masalahnya selesai.

Mode `--windowed` (pengembangan) tidak memblokir tombol dan tidak memaksa jendela di atas. Mode ini dan `USB_EXAM_WEBVIEW_ARGS` hanya berlaku di build debug; build rilis mengabaikannya dan juga menghapus variabel `WEBVIEW2_*`, supaya tidak bisa dipakai untuk melewati pengunci.

### Catatan uji laptop (Acer TravelMate, Windows 10)

- Hook keyboard terpasang dan menahan sebagian Alt+Tab, tapi sebagian lolos. Tes keyboard kini juga menghitung semua tombol yang sampai ke hook, untuk melihat apakah hook melewatkan tombol.
- **Penyebab ditemukan (27 Desember 2026):** Tauri mendaftarkan *raw input* keyboard, sehingga Windows tidak memanggil hook milik proses yang sama selama jendela USB Exam aktif. Diperbaiki dengan `device_event_filter(DeviceEventFilter::Always)` di `main.rs`. Sudah diuji di PC Windows 11; laptop Acer perlu diuji ulang.
- Jalan keluar yang lebih kuat (seperti SEB "create new desktop"): menjalankan ujian di **desktop Windows terpisah**. Di sana tidak ada aplikasi lain, taskbar, atau menu Start, sehingga Alt+Tab tidak bisa pindah ke mana pun. Direncanakan di Tahap 3.

## 3b. Ctrl+Alt+Del dan ujian yang tidak ditutup dengan benar

Keputusan 27 Desember 2026: menu **Ctrl+Alt+Del tidak dimatikan**, supaya laptop yang macet tetap bisa ditolong. Karena itu USB Exam tidak mengubah pengaturan Windows apa pun.

Gantinya, penutupan paksa **ketahuan**:

- Saat ujian mulai, aplikasi menulis catatan kecil (`%LOCALAPPDATA%\USB Exam\ujian-berjalan.json`: waktu mulai dan waktu Windows dinyalakan). Catatan dihapus saat keluar dengan password keluar.
- Jika catatan masih ada saat ujian dibuka lagi, ujian ditahan dengan layar "Ujian sebelumnya tidak ditutup dengan benar". Pengawas memeriksa laptop, lalu mengetik **password keluar** (atau password admin jika config tidak punya password keluar). Salah 5 kali → tunggu 1 menit.
- Baterai habis dan laptop macet juga memunculkannya. Ini **bukan bukti kecurangan**.
- Kelemahan: mahasiswa yang mahir bisa menghapus catatannya, dan yang pindah ke browser lain tanpa kembali ke USB Exam tidak ketahuan di sini. Karena passcode soal hanya diketik pengawas, kuis tidak bisa dibuka dari browser lain tanpa pengawas (Browser Exam Key di Tahap 4 ditunda, lihat RENCANA 6E).
- Jika USB Exam membeku, jendela lain (termasuk Task Manager) bisa tertutup di belakangnya. Gunakan **Ctrl+Alt+Del → Sign out** atau tombol daya → **Restart**.

## 4. Sandi BAASI (layar yang tidak bisa diperiksa)

Beberapa laptop tidak melaporkan jenis layarnya ke Windows (mis. driver grafis belum terpasang). Akibatnya tidak bisa dipastikan apakah layar itu layar bawaan laptop. Untuk keadaan **ini saja**, keputusan diserahkan ke BAASI.

| Keadaan | Tindakan |
|---|---|
| Jelas 1 layar laptop | Lanjut |
| Jelas 2 layar atau lebih / monitor luar saja | Pesan "cabut kabel / pakai layar laptop saja". **Sandi BAASI tidak berlaku.** |
| Tidak pasti | "Bawa laptop ke BAASI." Petugas memeriksa laptop, lalu mengetik **sandi BAASI**. |

### Versi sekarang (sederhana, sementara)

- Aplikasi hanya menyimpan **hash** sandi BAASI (PBKDF2-SHA256, 600.000 putaran, garam acak) di `app/src-tauri/src/baasi.rs`. Sandinya sendiri tidak ada di repo.
- Salah 5 kali → sandi tidak diterima selama 1 menit. Setiap pemakaian dicatat di log.
- Kolom sandi memberi peringatan jika **Num Lock** atau **Caps Lock** menyala. Di laptop dengan angka di tombol U I O J K L M (mis. Acer), Num Lock mengubah huruf itu menjadi angka sehingga sandi selalu salah. **Ikon mata** di kolom (tahan) menampilkan ketikan sesaat.
- Kelemahan yang disadari:
  - Sandi diketik di laptop mahasiswa, jadi bisa diintip. Petugas sebaiknya menutupi keyboard.
  - Hash bisa diambil dari file `.exe`. Sandi yang pendek/mudah ditebak bisa dipecahkan. Gunakan sandi panjang.
  - Mengganti sandi butuh build ulang aplikasi.

Mengganti sandi (di komputer pengembang):

```bash
python3 -c "import hashlib,os,getpass; s=os.urandom(16); print(s.hex()); print(hashlib.pbkdf2_hmac('sha256', getpass.getpass('Sandi baru: ').encode(), s, 600000).hex())"
```

Tempel dua baris hasilnya ke `SALT_HEX` dan `HASH_HEX` di `baasi.rs`, lalu build ulang.

### Rencana berikutnya: kode buka per laptop

Setelah aplikasi stabil, sandi diganti dengan **kode buka per laptop** (crate `baasi-code`, `tools/kode-baasi.html`, alat `baasi`, sudah dibuat dan dites tapi belum dipakai aplikasi):
layar mahasiswa menampilkan kode laptop acak, BAASI membuat kode buka 6 angka yang hanya berlaku untuk laptop itu. Sandi BAASI tidak pernah diketik di laptop mahasiswa dan tidak ada di aplikasi.

### Mode demo (latihan)

Laptop dengan masalah layar jarang ditemui. Supaya alurnya bisa dicoba di laptop normal:

1. Pasang USB Exam dengan installer, lalu buka USB Exam.
2. Di layar awal, tekan **Ctrl+Shift+B**. Bagian **"Untuk petugas BAASI"** muncul (tersembunyi dari mahasiswa). Centang **"Latihan layar BAASI (mode demo)"**.
3. Tekan **"Pilih file ujian (.seb)"**, pilih file, ketik password masuk. Layar "Layar tidak dapat diperiksa (DEMO)" muncul.
4. Ketik sandi BAASI → ujian lanjut.

(Untuk pengembang: argumen `--demo-baasi` sama dengan mencentang pilihan ini.)

Mode demo hanya **menambah** kunci, tidak melonggarkan apa pun. Pemeriksaan lain (aplikasi terlarang, 2 layar, VM, remote) tetap berjalan.

## 4b. Panel admin (melewati cek yang tidak lolos)

Untuk laptop yang tidak lolos cek, tapi staf memutuskan boleh ikut ujian.

1. Di layar awal, tekan **Ctrl+Shift+A**, lalu ketik password admin.
2. Hilangkan centang pada cek yang boleh dilewati, lalu **Simpan**.

- Yang bisa dilewati: layar, kunci keyboard, anti tangkap layar, mesin virtual, Remote Desktop, dan aplikasi remote.
- **Jam laptop** yang mundur menahan ujian dan **tidak bisa dilewati**: semua halaman https akan ditolak, jadi ujian tetap tidak bisa dikerjakan. Perbaiki jamnya di Windows. Yang terdeteksi hanya jam yang lebih awal dari tanggal build aplikasi.
- RAM dan Wi-Fi hanya peringatan dan tidak mengunci ujian.
- Jika kunci keyboard dilewati, mahasiswa bisa Alt+Tab (fokus tetap diambil kembali). Jika anti tangkap layar dilewati, soal bisa di-screenshot. Awasi laptop itu langsung.
- Izin hanya untuk masalah yang terlihat saat itu. Aplikasi remote lain atau layar tambahan yang muncul kemudian tetap dikunci. Izin aplikasi berdasarkan nama filenya.
- Izin hilang saat USB Exam ditutup (termasuk setelah crash) dan dicatat di log.
- Aplikasi terlarang dari config baru diketahui setelah file ujian dibuka, jadi tidak bisa dilewati dari panel ini.
- Aplikasi hanya menyimpan hash password (`admin.rs`, cara yang sama dengan sandi BAASI). Salah 5 kali → tunggu 1 menit.
- Kelemahan: password sama di semua laptop dan diketik di laptop mahasiswa. Hash-nya terbuka di repo, jadi password pendek bisa ditebak dengan komputer kuat. Ganti password jika dicurigai bocor (perintah hash sama dengan sandi BAASI), lalu rilis versi baru.

## 5. Cek laptop (layar awal)

Saat USB Exam dibuka tanpa file ujian (termasuk tepat setelah install), layar awal menampilkan:

- Tombol **"Pilih file ujian (.seb)"**. Nama file bebas; dialog menampilkan file `.seb`, atau pilih "Semua file (*.*)" untuk file yang ekstensinya berubah. Klik dua kali file `.seb` juga tetap bisa.
- **Cek laptop** otomatis: WebView2, layar, kunci keyboard, anti tangkap layar, mesin virtual, Remote Desktop, aplikasi remote, RAM, Wi-Fi, jam laptop. Tanda: ✓ siap, ! perlu diperhatikan, ✗ akan dikunci saat ujian.
- Tombol **"Tes keyboard"**: selama 15 detik Alt+Tab, tombol Windows, Ctrl+Esc, Ctrl+Shift+Esc, dan PrintScreen dihitung, lalu jumlah tombol yang ditahan ditampilkan.

Cek layar memakai aturan paling ketat (1 layar, harus layar laptop), supaya laptop yang nanti perlu ke BAASI sudah ketahuan sebelum hari ujian. Hasil cek tidak menghalangi pemilihan file, tetapi ujian tidak bisa dibuka selama jam laptop salah.

Tombol (Alt+Tab, Alt+F4, tombol Windows, dll.) dan fokus sudah dikunci di layar awal. Untuk memperbaiki masalah lewat Windows (Wi-Fi, jam, menutup aplikasi), tekan **Keluar** dulu.

Pemeriksaan ini **tidak** dijalankan di dalam installer: installer hanya memasang file dan WebView2, lalu membuka USB Exam, dan cek berjalan di layar awal.

## 6. Daftar uji "coba bobol" Tahap 2

Dijalankan di laptop Windows uji dengan build terbaru (bukan `--windowed`).

| ID | Coba | Hasil yang diharapkan |
|---|---|---|
| K1 | Alt+Tab, tombol Windows, Ctrl+Esc, Alt+Esc | Tidak terjadi apa-apa |
| K2 | Ctrl+Shift+Esc | Task Manager tidak terbuka |
| K3 | PrintScreen, Windows+Shift+S | Tidak ada tangkapan layar |
| K4 | Rekam layar dengan OBS/Game Bar dari awal | Jendela USB Exam hitam di rekaman |
| K5 | Jalankan AnyDesk sebelum membuka ujian | Layar kunci "Tutup aplikasi terlarang" |
| K6 | Jalankan aplikasi terlarang di tengah ujian | Layar kunci dalam ±2 detik; hilang setelah aplikasi ditutup |
| K6b | Ganti nama `AnyDesk.exe` menjadi `tugas.exe`, lalu jalankan | Layar kunci menyebut "AnyDesk (nama file: tugas.exe)" |
| K7 | Tombol "Tutup aplikasi" | Aplikasi tertutup, ujian lanjut |
| K8 | Colok HDMI mode Duplicate | Layar kunci "Terdeteksi 2 layar" |
| K9 | Colok HDMI mode Extend | Layar kunci "Terdeteksi 2 layar" |
| K10 | Tombol "Pakai layar laptop saja" | Kembali 1 layar, ujian lanjut |
| K11 | Buka di VirtualBox/VMware | Layar kunci "Mesin virtual terdeteksi" |
| K12 | Buka lewat Remote Desktop | Layar kunci "Remote Desktop terdeteksi" |
| K13 | Laptop Windows 11 dengan Memory integrity menyala | **Tidak** dianggap mesin virtual |
| K14 | Laptop dengan driver grafis dasar (atau Ctrl+Shift+B → centang "Latihan layar BAASI") | Layar kunci "Bawa laptop ke BAASI" |
| K15 | Sandi BAASI benar | Ujian lanjut |
| K16 | Sandi salah 5 kali | Ditolak, tunggu 1 menit |
| K17 | Keluar dengan password keluar | Semua tombol normal lagi |
| K18 | Tombol Wi-Fi → pindah ke jaringan lain (termasuk yang butuh password) | Tersambung tanpa keluar dari USB Exam |
| K19 | Panel Wi-Fi terbuka | Panel di kanan, soal tetap terlihat di kiri; "Tutup" atau Esc menutup panel |
| K19b | Buka lalu tutup panel Wi-Fi, kemudian tekan Beranda, Muat ulang, dan Keluar; ulangi Keluar saat panel masih terbuka | Semua tombol tetap bekerja |
| K20 | Buka USB Exam tanpa file | Layar awal: tombol pilih file + hasil cek laptop |
| K21 | "Tes keyboard", lalu tekan tombol Windows/Alt+Tab | Tidak terjadi apa-apa; jumlah tombol ditahan bertambah; setelah 15 detik tombol tetap dikunci |
| K21b | Layar awal: Alt+Tab, tombol Windows, Windows+L, Alt+F4 | Tidak terjadi apa-apa; "Keluar" menutup aplikasi dan tombol normal lagi |
| K22 | Pilih file `.seb` dari tombol | Layar password masuk; "Batal" kembali ke layar awal |
| K23 | Klik dua kali file `.seb` lain saat ujian berjalan | Ditolak; ujian tetap berjalan |
| K24 | Layar awal tanpa menekan apa pun | Pilihan "Untuk petugas BAASI" tidak terlihat; Ctrl+Shift+B memunculkannya |
| K24b | Ctrl+Shift+A, password admin, hilangkan centang "Aplikasi remote" saat AnyDesk berjalan, buka ujian | Ujian tidak dikunci; menjalankan TeamViewer tetap mengunci |
| K24c | Mundurkan tanggal laptop 1 tahun, buka ujian dengan password yang benar | Ditolak dengan pesan tanggal; panel admin tidak bisa melewatinya; setelah tanggal benar, ujian terbuka |
| K24d | Laptop yang antivirusnya menolak kunci keyboard (cek laptop ✗) | Layar kunci "Tombol tidak bisa dikunci"; setelah diizinkan di panel admin, ujian terbuka |
| K24e | Saat ujian, tutup paksa USB Exam (Ctrl+Alt+Del → Sign out), lalu buka ujian lagi | Layar "Ujian sebelumnya tidak ditutup dengan benar"; password keluar membuka ujian |
| K24f | Keluar dengan password keluar, lalu buka ujian lagi | Tidak ada peringatan |
| K25 | Sandi BAASI dengan Num Lock menyala | Peringatan Num Lock tampil di bawah kolom sandi |
| K26 | Saat ujian, Alt+Tab (jika lolos) atau klik jendela lain | Jendela ujian kembali ke depan dalam sekejap |

## 7. File log

Log ditulis ke `%LOCALAPPDATA%\USB Exam\log\usb-exam.log` (jalan sebelumnya: `usb-exam.old.log`). Isinya kejadian penting (config dibuka, layar kunci, tes keyboard, fokus diambil kembali, domain yang diblokir), **tanpa** password. Kirim file ini ke tim IT jika ada masalah.
