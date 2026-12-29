# REST API akun · 0.1.0

Base URL target: `https://terminal.fadelnuariko.web.id/api`. Lokal: `http://127.0.0.1:8787/api`. Tidak ada prefix `/v1`. Untuk semua POST gunakan `Content-Type: application/json`; batas body 8192 byte. Kirim hanya field yang didokumentasikan. ID berupa string. Sukses HTTP 200. Gunakan [tes API](../sync-server/tests/accounts.py) sebagai contoh yang dapat dijalankan.

## Tanpa token

- `GET /status` → `{"configured":false}` bila organisasi belum dibuat. Bukan indikator bahwa TLS atau desktop berhasil terhubung.
- `POST /setup` → `{token}`. Body `{code, organization, email, name, password}`. Kode dari `HARBOR_SETUP`, hanya untuk owner pertama.
- `POST /join` → `{token}`. Body `{code, email, name, password}`. Hanya kode aktif yang cocok dengan email, sekali pakai. Peran awal `member`.
- `POST /login` → `{token}`. Body `{email, password}`. Akun nonaktif ditolak.

Contoh JSON login (data contoh, bukan akun bawaan):

```json
{"email":"anggota@example.test","password":"contoh-bukan-sandi-asli"}
```

Password baru minimal 12 karakter dan maksimal 512 byte. Email dinormalisasi ke huruf kecil. Tidak ada pengiriman SMTP. Link `/#join=<kode>` dibaca panel, bukan endpoint API. Perlakukan kode sebagai rahasia, bukan bukti kepemilikan email.

## Dengan token

Header `Authorization: Bearer <token>`. JWT HS256 berlaku 1 jam; role dan generasi token diperiksa ke database. Belum ada refresh token. Panel menyimpan token di memori: muat ulang berarti login kembali. Operasi perubahan tanpa hasil khusus mengembalikan `{"ok":true}`.

**Semua akun aktif**

- `GET /me` → `{id, email, name, role, organization}`.
- `POST /password` body `{password, new_password}`. `password` adalah sandi lama. Setelah sukses, login kembali di semua perangkat.
- `POST /logout` body `{}`. Mengakhiri seluruh sesi web akun, bukan satu perangkat.

**Owner dan admin**

- `GET /members` → array `{id, name, email, role, active}`. `active` boolean.
- `GET /invites` → array `{id, email, expires}`. Waktu Unix dalam detik; kode tidak bisa dibaca ulang.
- `POST /invite` body `{email}` → `{code, expires}`. Masa berlaku 24 jam. Cabut undangan lama sebelum menerbitkan ulang.
- `POST /revoke` body `{id}` untuk ID undangan, bukan ID anggota.
- `POST /member` body `{"id":"<id-anggota>","role":"member","active":false}`. Kirim role dan status lengkap. Owner dapat mengatur admin atau member; admin hanya dapat mengatur status member biasa. Owner tidak dapat diubah. Pembaruan membatalkan token target. Penurunan admin atau penangguhannya membatalkan undangan yang dibuatnya.

## Kegagalan

Error aplikasi umumnya `{"error":"pesan"}`; validasi JSON Axum atau reverse proxy dapat menghasilkan teks biasa. Tangani HTTP status, bukan string pesan. `400` input salah, `401` sesi/login/sandi lama tidak valid, `403` izin atau kode ditolak, `409` konflik, `413` body terlalu besar, `415/422` format atau tipe salah, `429` batas permintaan, `500` kesalahan internal. Jangan retry login otomatis dalam loop. Jangan catat password, token atau link undangan ke log.

Tidak ada endpoint untuk SSH, vault, tim, reset password terlupa, transfer owner atau penghapusan permanen akun.
