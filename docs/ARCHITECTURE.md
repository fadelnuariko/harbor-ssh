# Arsitektur saat ini

```text
Desktop macOS                                   Server Ubuntu (target)
TypeScript + xterm.js                            Browser admin / anggota
        │ Tauri IPC + Channel                            │ HTTPS
        ▼                                                ▼
client/src/main.rs                               Nginx atau Caddy
  ├─ vault.rs → personal.sqlite                           │ loopback :8787
  └─ ssh.rs → russh → host SSH                   Axum → SQLx → accounts.sqlite
```

Tidak ada koneksi desktop–portal dalam rilis ini. SSH berlangsung langsung dari perangkat ke host, bukan melalui API. Menjadi owner portal tidak memberikan akses ke vault personal. Peran aplikasi bukan akun OS.

## Desktop

- `client/src/main.rs` menangani `unlock`, `list_hosts`, `save_host`, `delete_host`, `connect`, `input`, `resize`, `disconnect`. Satu UUID per sesi, antrean input terbatas per tab, keluaran byte dikirim sebagai base64 melalui Channel. Base64 hanya format transport, bukan enkripsi.
- `client/src/ssh.rs` memeriksa fingerprint SHA-256 sebelum autentikasi. Host baru memicu `TRUST:`; pengguna harus memverifikasi fingerprint di luar aplikasi. Perubahan pin ditolak. Belum ada UI reset pin. Timeout pembukaan 20 detik dan penulisan 15 detik; keepalive 30 detik. PTY `xterm-256color`. Tidak ada keyboard-interactive/MFA.
- `client/src/vault.rs` memakai rusqlite. `client/schema.sql`: satu baris `vault` dengan id 1, salt 16 byte, nonce acak 12 byte tiap tulis, ciphertext bertag. Argon2id v19 (19456 KiB, 2 iterasi, 1 lane) menghasilkan kunci AES-256-GCM; AAD `harbor-ssh/v1`. Snapshot JSON memuat metadata host, credential dan pin host:port. Transaksi tulis `IMMEDIATE`; biaya pembacaan bertambah seiring ukuran vault. Daftar host yang dikirim ke UI tidak menyertakan secret.
- Masukkan ulang credential bila host, port, username atau metode autentikasi berubah. Perubahan label/tag boleh mempertahankan credential. Setelah unlock, metadata tersedia untuk pencarian di memori. Keluar dari aplikasi untuk mengunci kembali. Tidak ada jaminan penghapusan memori WebView, perlindungan rollback file, atau perlindungan perangkat yang telah dikuasai pihak lain.
- Database macOS: `~/Library/Application Support/internal.harbor.ssh/personal.sqlite`. Tutup aplikasi sebelum membuat salinan terlindungi. Tidak ada reset master password. Jangan memindahkan file ini untuk berbagi akun.

## Portal organisasi

`sync-server/src/main.rs` mengatur HTTP, JWT, transaksi dan otorisasi. `src/lib.rs` di crate tersebut menangani validasi, Argon2 dan error. HTML/CSS/JS dari `web/` ditanam saat kompilasi. Perubahan panel memerlukan rebuild server. Tidak perlu CORS untuk panel karena origin sama.

`accounts.sql` membuat `organization` (satu baris), `accounts` (email unik, hash Argon2, role, status, generasi token), dan `invitations` (digest kode, email, pembuat, kedaluwarsa). Hanya ada satu owner. Password login adalah input autentikasi melalui HTTPS, bukan password vault. Database ini tidak dienkripsi secara keseluruhan; nama dan email harus dianggap data pribadi. Backup dan secret server wajib dilindungi.

`CREATE TABLE IF NOT EXISTS` bukan mekanisme migrasi versi. Siapkan migrasi dan uji restore sebelum mengubah skema yang berisi data. Lihat [API](API.md), [operasi Ubuntu](../sync-server/README.md) dan [rancangan sharing](SHARING.md).
