# Arsitektur saat ini

```text
Desktop macOS / Ubuntu / Windows                Server Ubuntu
TypeScript + xterm.js                            Browser admin / anggota
        │ Tauri IPC + Channel                            │ HTTPS
        ▼                                                ▼
client/src/main.rs                               Nginx atau Caddy
  ├─ vault.rs → personal.sqlite                           │ loopback :8787
  ├─ ssh.rs → russh → host SSH                   Axum → SQLx → accounts.sqlite
  ├─ share.rs, team.rs → HPKE (segel/buka)                │
  └─ account.rs → HTTPS → /api/* (hanya ciphertext) ──────┘
```

Desktop dapat login ke portal. Setiap akun dapat membagikan host miliknya ke akun terpilih; record disegel di perangkat pengirim dan hanya dapat dibuka perangkat penerima, sehingga portal hanya menyimpan ciphertext dan label. Vault personal tidak pernah disinkronkan. SSH berlangsung langsung dari perangkat ke host, bukan melalui API. Menjadi owner portal tidak memberikan akses ke vault personal. Peran aplikasi bukan akun OS.

## Desktop

- `client/src/main.rs` menangani `unlock`, `list_hosts` (host dan kategori), `save_host`, `set_category`, `delete_host`, `connect`, `input`, `resize`, `disconnect`. Satu UUID per sesi, antrean input terbatas per tab, keluaran byte dikirim sebagai base64 melalui Channel. Base64 hanya format transport, bukan enkripsi.
- `client/src/account.rs` menangani `sign_in`, `account_status`, `sign_out` lewat `ureq` dengan rustls (provider ring, root WebPKI bawaan, bukan trust store sistem). Hanya `https://` yang diterima, kecuali `http://127.0.0.1` dan `http://localhost` untuk pengembangan; redirect tidak diikuti. Login bersifat opsional dan terpisah dari unlock: tidak ada credential SSH atau isi vault yang dikirim, dan kegagalan API tidak memengaruhi vault. Token hanya berada di memori proses Rust; UI menerima profil saja, dan alamat server serta email terakhir disimpan di `localStorage`. Menutup aplikasi berarti login kembali. UI memeriksa sesi tiap 5 menit: penolakan server (`401`) mengakhiri sesi lokal, gangguan jaringan tidak. `sign_out` hanya melupakan token di perangkat ini karena `/api/logout` mengakhiri semua sesi akun. JWT server berlaku 1 jam tanpa refresh token, jadi sesi desktop berakhir paling lama 1 jam setelah login.
- `client/src/share.rs` menyegel dan membuka record dengan crate `hpke` (RFC 9180: X25519, HKDF-SHA256, AES-256-GCM, mode Auth). Kunci privat perangkat dibuat sekali dan disimpan di dalam snapshot vault terenkripsi. `client/src/team.rs` menggabungkannya dengan API: `sync_team` mendaftarkan kunci publik lalu mengambil dan membuka bagian untuk akun ini, `share_targets` memuat akun beserta fingerprint kuncinya, `share_host` menyegel host untuk akun terpilih, `stop_sharing` menarik bagian milik akun ini. UI menggabungkan host pribadi dan server bersama dalam satu daftar (`client/ui/src/groups.ts`) dengan ikon asal. Kategori dipilih atau diketik lewat `client/ui/src/combo.ts`, dan host dapat diseret ke kategori lain; penyeretan memakai pointer event karena drag-and-drop HTML5 tidak seragam di WebView desktop. Server bersama yang sudah dibuka hanya berada di memori proses selama masuk ke akun, tidak ditulis ke disk, dan rahasianya tidak dikirim ke UI. Record yang gagal diverifikasi disembunyikan. Rincian dan batasnya di [SHARING.md](SHARING.md).
- `client/src/ssh.rs` memeriksa fingerprint SHA-256 sebelum autentikasi. Host baru memicu `TRUST:`; pengguna harus memverifikasi fingerprint di luar aplikasi. Perubahan pin ditolak. Belum ada UI reset pin. Timeout pembukaan 20 detik dan penulisan 15 detik; keepalive 30 detik. PTY `xterm-256color`. Tidak ada keyboard-interactive/MFA.
- `client/src/vault.rs` memakai rusqlite. `client/schema.sql`: satu baris `vault` dengan id 1, salt 16 byte, nonce acak 12 byte tiap tulis, ciphertext bertag. Argon2id v19 (19456 KiB, 2 iterasi, 1 lane) menghasilkan kunci AES-256-GCM; AAD `harbor-ssh/v1`. Snapshot JSON memuat metadata host, credential, pin host:port dan kategori lokal (ID host → nama, paling panjang 40 karakter; tidak ikut disegel saat berbagi dan tidak pernah dikirim). Transaksi tulis `IMMEDIATE`; biaya pembacaan bertambah seiring ukuran vault. Daftar host yang dikirim ke UI tidak menyertakan secret.
- Masukkan ulang credential bila host, port, username atau metode autentikasi berubah. Perubahan label/tag boleh mempertahankan credential. Setelah unlock, metadata tersedia untuk pencarian di memori. Keluar dari aplikasi untuk mengunci kembali. Tidak ada jaminan penghapusan memori WebView, perlindungan rollback file, atau perlindungan perangkat yang telah dikuasai pihak lain.
- Database macOS: `~/Library/Application Support/internal.harbor.ssh/personal.sqlite`. Tutup aplikasi sebelum membuat salinan terlindungi. Tidak ada reset master password. Jangan memindahkan file ini untuk berbagi akun.

## Portal organisasi

`sync-server/src/main.rs` mengatur HTTP, JWT, transaksi dan otorisasi. `src/lib.rs` di crate tersebut menangani validasi, Argon2 dan error. HTML/CSS/JS dari `web/` ditanam saat kompilasi. Perubahan panel memerlukan rebuild server. Tidak perlu CORS untuk panel karena origin sama.

`accounts.sql` membuat `organization` (satu baris), `accounts` (email unik, hash Argon2, role, status, generasi token), `invitations` (digest kode, email, pembuat, kedaluwarsa), serta untuk berbagi: `devices` (satu kunci publik per akun), `shares` (ID, label, pengirim, versi) dan `grants` (ciphertext per penerima). `src/share.rs` menegakkan siapa yang boleh menulis dan bahwa tiap akun hanya menerima ciphertext miliknya. Label server tersimpan terbaca. Hanya ada satu owner. Password login adalah input autentikasi melalui HTTPS, bukan password vault. Database ini tidak dienkripsi secara keseluruhan; nama dan email harus dianggap data pribadi. Backup dan secret server wajib dilindungi.

`CREATE TABLE IF NOT EXISTS` cukup untuk menambah tabel baru (begitulah tabel berbagi muncul saat update), tetapi bukan mekanisme migrasi versi. Siapkan migrasi dan uji restore sebelum mengubah skema yang berisi data. Lihat [API](API.md), [operasi Ubuntu](../sync-server/README.md) dan [berbagi akses](SHARING.md).
