# REST API akun · 0.1.0

Base URL target: `https://terminal.fadelnuariko.web.id/api`. Lokal: `http://127.0.0.1:8787/api`. Tidak ada prefix `/v1`. Untuk semua POST gunakan `Content-Type: application/json`; batas body 8192 byte (1 MiB untuk `/share`). Kirim hanya field yang didokumentasikan. ID berupa string. Sukses HTTP 200. Gunakan [tes API](../sync-server/tests/accounts.py) sebagai contoh yang dapat dijalankan.

## Tanpa token

- `GET /status` → `{"configured":false}` bila organisasi belum dibuat. Bukan indikator bahwa TLS atau desktop berhasil terhubung.
- `POST /setup` → `{token}`. Body `{code, organization, email, name, password}`. Kode dari `HARBOR_SETUP`, hanya untuk owner pertama.
- `POST /join` → `{token}`. Body `{code, email, name, password}`. Hanya kode aktif yang cocok dengan email, sekali pakai. Peran awal `member`.
- `POST /login` → `{token}`. Body `{email, password}`. Akun nonaktif ditolak.
- `POST /session/open` → `{token, refresh}`. Body `{email, password}`. Seperti `/login`, ditambah sesi perangkat: `refresh` adalah token acak yang hanya ditampilkan sekali; server menyimpan SHA-256-nya saja. Dipakai aplikasi desktop.
- `POST /session/renew` → `{token}`. Body `{refresh}`. Menukar sesi perangkat dengan JWT baru dan memperpanjang sesi 30 hari sejak pemakaian terakhir. `401` bila sesi sudah berakhir.
- `POST /session/close` → `{"ok":true}`. Body `{refresh}`. Mengakhiri satu sesi perangkat itu saja.

Contoh JSON login (data contoh, bukan akun bawaan):

```json
{"email":"anggota@example.test","password":"contoh-bukan-sandi-asli"}
```

Password baru minimal 12 karakter dan maksimal 512 byte. Email dinormalisasi ke huruf kecil. Tidak ada pengiriman SMTP. Link `/#join=<kode>` dibaca panel, bukan endpoint API. Perlakukan kode sebagai rahasia, bukan bukti kepemilikan email.

## Dengan token

Header `Authorization: Bearer <token>`. JWT HS256 berlaku 1 jam; role dan generasi token diperiksa ke database. Desktop memperbaruinya lewat sesi perangkat (`/session/renew`); panel web tidak memakai sesi perangkat dan menyimpan token di memori: muat ulang berarti login kembali. Sesi perangkat berakhir setelah 30 hari tidak dipakai, saat ditutup, atau saat password diganti, akun ditangguhkan atau perannya diubah. Paling banyak 10 sesi perangkat per akun; yang paling lama tidak dipakai digantikan. Operasi perubahan tanpa hasil khusus mengembalikan `{"ok":true}`.

**Semua akun aktif**

- `GET /me` → `{id, email, name, role, organization}`.
- `POST /password` body `{password, new_password}`. `password` adalah sandi lama. Setelah sukses, login kembali di semua perangkat, termasuk desktop.
- `POST /logout` body `{}`. Mengakhiri seluruh JWT akun yang sudah terbit (semua sesi web). Sesi perangkat desktop tetap berlaku dan mengambil JWT baru; untuk mengakhirinya juga, ganti password.

**Owner dan admin**

- `GET /members` → array `{id, name, email, role, active}`. `active` boolean.
- `GET /invites` → array `{id, email, expires}`. Waktu Unix dalam detik; kode tidak bisa dibaca ulang.
- `POST /invite` body `{email}` → `{code, expires}`. Masa berlaku 24 jam. Cabut undangan lama sebelum menerbitkan ulang.
- `POST /revoke` body `{id}` untuk ID undangan, bukan ID anggota.
- `POST /member` body `{"id":"<id-anggota>","role":"member","active":false}`. Kirim role dan status lengkap. Owner dapat mengatur admin atau member; admin hanya dapat mengatur status member biasa. Owner tidak dapat diubah. Pembaruan membatalkan token target. Penurunan admin atau penangguhannya membatalkan undangan yang dibuatnya.

## Berbagi server

Semua nilai biner berupa base64 standar. Server hanya menyimpan dan meneruskan; penyegelan dan pembukaan dilakukan aplikasi desktop dengan HPKE (lihat [SHARING.md](SHARING.md)). Jangan pernah mengirim alamat, username atau credential dalam bentuk terbaca.

**Semua akun aktif**

- `POST /device` body `{key, replace?}`. Mendaftarkan kunci publik X25519 32 byte milik perangkat. Mengirim ulang kunci yang sama aman. Kunci berbeda → `409`, kecuali `replace:true`, yang mengganti kunci dan menghapus semua bagian untuk akun itu.
- `GET /shares` → array `{id, label, version, updated, sender:{id,name,email}, key, encapped, sealed}`: hanya bagian untuk akun pemanggil. `key` adalah kunci publik pengirim saat menyegel.
- `GET /devices` → array `{id, name, email, role, key}` akun aktif; `key` bernilai `null` bila akun belum pernah masuk di desktop.
- `GET /access` → array `{id, label, version, updated, sender:{id,name}, accounts:[{id,name,email}]}`. Tanpa ciphertext. Owner dan admin menerima semua bagian; akun lain hanya bagian yang ia kirim sendiri.
- `POST /share` body `{id, base, label, key, grants:[{account, key, encapped, sealed}]}` → `{version}`. `id` UUID huruf kecil. `base` 0 untuk bagian baru, selain itu versi saat ini; seluruh daftar penerima diganti. Hanya pengirim sebuah bagian yang dapat menggantinya; akun lain mendapat `409`, termasuk owner. `key` harus sama dengan kunci terdaftar pemanggil, dan `key` tiap grant harus sama dengan kunci terdaftar penerima saat ini; bila tidak → `409`. 1–50 penerima, `encapped` 32 byte, `sealed` 16–8192 byte. Satu akun paling banyak memegang 200 bagian; bagian baru berikutnya → `429`.
- `POST /unshare` body `{id, account?}`. Dengan `account` mencabut satu penerima; tanpa itu menghapus bagian. Diizinkan untuk pengirim bagian itu, owner dan admin; akun lain → `403`, ID tak dikenal → `409`. Bagian tanpa penerima ikut terhapus. Menonaktifkan akun lewat `/member` menghapus semua bagian untuk akun itu.

Mencabut hanya menghapus ciphertext di server. Credential yang sudah dibuka di perangkat penerima harus dirotasi di host SSH.

## Kegagalan

Error aplikasi umumnya `{"error":"pesan"}`; validasi JSON Axum atau reverse proxy dapat menghasilkan teks biasa. Tangani HTTP status, bukan string pesan. `400` input salah, `401` sesi/login/sandi lama tidak valid, `403` izin atau kode ditolak, `409` konflik, `413` body terlalu besar, `415/422` format atau tipe salah, `429` batas permintaan atau batas jumlah bagian, `500` kesalahan internal. Jangan retry login otomatis dalam loop. Jangan catat password, token atau link undangan ke log.

Tidak ada endpoint yang membuka koneksi SSH atau menerima isi vault dalam bentuk terbaca. Belum ada grup/tim, reset password terlupa, transfer owner atau penghapusan permanen akun.
