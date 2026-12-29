# Harbor SSH

Klien SSH desktop ringan untuk tim internal. **Saat ini ada dua aplikasi yang berjalan terpisah:** desktop untuk SSH pribadi dan portal web untuk akun organisasi. Mendaftarkan anggota di portal **belum** memberikan akses SSH.

**Mulai dari [serah terima proyek](HANDOFF.md)** jika Anda akan melanjutkan pengembangan. Snapshot 29 Desember 2026 · versi uji internal 0.1.0.

## Pilih panduan

- [Status, prioritas dan keputusan terbuka](HANDOFF.md)
- [Arsitektur, penyimpanan dan batas keamanan](docs/ARCHITECTURE.md)
- [Build dari nol, pengujian dan packaging](docs/DEVELOPMENT.md)
- [Kontrak REST API akun](docs/API.md)
- [Instalasi Ubuntu, HTTPS, pendaftaran dan backup](sync-server/README.md)
- [Rancangan Shared Vault dan E2EE — belum diimplementasikan](docs/SHARING.md)

## Menjalankan proyek

Jalankan dari direktori yang memuat `Cargo.toml`. Workspace memakai Rust stable dan `Cargo.lock`. Tanpa `-p`, Cargo memilih `client`.

**Portal akun saja** — perlu Cargo, toolchain C dan OpenSSL CLI; tidak perlu Node.js. Gunakan database sementara untuk eksplorasi:

```bash
cargo build --locked -p sync-server
python3 sync-server/tests/accounts.py target/debug/sync-server
```

Untuk membuka portal secara interaktif lihat [server pengembangan](docs/DEVELOPMENT.md#portal-akun-lokal). Target deployment: `https://terminal.fadelnuariko.web.id`, bukan alamat yang sudah dipastikan aktif.

**Desktop macOS Apple Silicon** — perlu prasyarat Tauri v2 dan Node.js 22.12+:

```bash
npm --prefix client/ui ci
npm --prefix client/ui run build
cargo run --locked --release -p client
```

Gunakan data uji. Password vault dibuat pada pembukaan pertama, tidak dapat direset, dan berbeda dari password akun web. Verifikasi fingerprint SSH lewat kanal tepercaya sebelum menyetujui host baru.

## Peta workspace

```text
Cargo.toml, Cargo.lock       Workspace dua crate
client/src/                  Tauri IPC, vault pribadi, russh
client/ui/                   TypeScript, Vite, Tailwind, xterm.js
client/schema.sql            Skema aktif SQLite desktop
sync-server/src/             API Axum dan autentikasi
sync-server/web/             Portal HTML/CSS/JS yang ditanam dalam binary
sync-server/accounts.sql     Skema aktif SQLite akun organisasi
sync-server/deploy/          Installer, systemd, Caddy, Nginx, cross-build
sync-server/tests/           Tes REST dan Chrome
tests/                       Tes desktop, rancangan skema, packaging macOS
docs/                        Dokumentasi teknis lintas komponen
```

`client/team-cache.sql` dan `sync-server/schema.sql` adalah **draf**, bukan migrasi. Jangan jalankan terhadap database aktif.
