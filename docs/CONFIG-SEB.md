# Format file `.seb`

Format ini dipahami dengan membuka config ujian kampus (config aslinya tidak disertakan di repo).
Implementasi: [`crates/seb-config`](../crates/seb-config/src/lib.rs).

## Lapisan

```
file .seb
└── gzip
    └── 4 byte prefix
        ├── "plnd"  → tanpa enkripsi
        ├── "pswd"  → dienkripsi password
        ├── "pwcc"  → dienkripsi password, config untuk mengatur client
        └── "pkhs"  → dienkripsi sertifikat (public key hash)
            └── RNCryptor v3 (byte versi = 3, opsi = 1)
                └── gzip
                    └── XML plist (pengaturan)
```

## RNCryptor v3

| Bagian | Ukuran |
|---|---|
| versi, opsi | 1 + 1 byte |
| encryption salt | 8 byte |
| HMAC salt | 8 byte |
| IV | 16 byte |
| ciphertext (AES-256-CBC, PKCS7) | sisa |
| HMAC-SHA256 | 32 byte terakhir |

- Kunci: PBKDF2-HMAC-SHA1, 10.000 iterasi, 32 byte (satu untuk enkripsi, satu untuk HMAC).
- Untuk `pwcc`, password yang dipakai adalah **SHA-256 hex (huruf kecil) dari password masuk**, bukan password mentah.
- Cek HMAC dulu sebelum dekripsi → password salah langsung terdeteksi.

## Pengaturan

Daftar pengaturan yang dipakai USB Exam ada di [PRD.md](PRD.md), Lampiran A.

Untuk melihat isi config tertentu (tim IT):

```bash
cargo run -p seb-config --bin seb-inspect -- ujian.seb          # ringkasan
cargo run -p seb-config --bin seb-inspect -- ujian.seb --raw    # semua kunci
```

Config ujian asli dan hasil bukaannya **tidak boleh** dimasukkan ke repo (simpan di `private/`).
