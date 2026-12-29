# Serah terima Harbor SSH

**Snapshot 29 Desember 2026 · 0.1.0 · untuk pengujian internal**

Tujuan: alternatif SSH desktop ringan untuk tim, dengan pengelolaan akses bersama yang di-host sendiri. Prioritas: stabilitas, konsumsi sumber daya rendah dan desain sederhana. Nama Harbor SSH masih nama kerja. Bahasa panel akun Indonesia; desktop Inggris.

## Yang bisa dipakai sekarang

- **Desktop macOS ARM64 (fase 1–1.5):** vault personal terenkripsi, tambah/edit/hapus host, tag dan pencarian, login SSH password atau private key, verifikasi fingerprint, terminal multi-tab, resize, disconnect, reconnect manual. Paket `.app` ditandatangani ad-hoc, belum dinotariskan.
- **Portal akun (fase 2A dan sebagian 2B):** satu organisasi per instalasi, setup owner, login, undangan sekali pakai, perubahan peran, penangguhan, aktivasi, ganti password, logout. Portal dan API berada dalam satu binary Rust. Tidak ada SMTP atau registrasi publik.
- **Login desktop ke portal:** opsional, terpisah dari unlock vault, hanya menampilkan nama, peran dan organisasi. Belum ada data yang dibagikan. Sesi berakhir paling lama 1 jam setelah login karena server belum punya refresh token atau sesi per perangkat.
- **Paket desktop lain:** `.deb` Ubuntu x86_64 dan `.exe` Windows x64 dibangun oleh `.github/workflows/desktop.yml`. CI hanya membuktikan aplikasi menyala; UI-nya belum pernah diuji di kedua platform.
- **Belum tersedia:** grup tim, izin per vault, sharing SSH, distribusi kunci, sync dan resolusi konflik. Portal tidak menerima private key SSH. Penangguhan akun web tidak memutus sesi SSH.

## Mulai kerja di sini

1. Clone `git@github.com:fadelnuariko/harbor-ssh.git`. Repositori ini publik. Jangan commit `target`, file `.env`, backup, database atau secret apa pun.
2. Baca `README.md` dan `docs/DEVELOPMENT.md`. Jalankan tes REST terlebih dahulu; tidak perlu desktop untuk mengembangkan backend. Untuk UI desktop, build `client/ui` sebelum Cargo.
3. **Deployment ditangani pemilik proyek.** Portal aktif di `https://terminal.fadelnuariko.web.id` di belakang Caddy dan sudah berisi akun owner. Jangan instal ulang atau menjalankan setup uji di sana. Panduan ada di `sync-server/README.md`.
4. Pastikan pilihan akses di bawah disetujui sebelum membuat migrasi. Jangan gunakan data pelanggan untuk tes. Jangan meminta master password atau kunci privat melalui chat.

## Keputusan produk yang masih terbuka

**Bolehkah perangkat anggota menerima credential SSH permanen?** Belum ada jawaban final. Ini menentukan pekerjaan berikutnya.

- **Boleh:** shared vault E2EE. Server hanya menyimpan ciphertext; perangkat anggota dapat mendekripsi dan berpotensi mengekspor rahasia. Untuk mencabut akses, rotasi credential pada host tujuan juga diperlukan. Baca `docs/SHARING.md`.
- **Tidak boleh:** tinjau SSH certificate berumur pendek atau gateway. Perlu otorisasi dan konfigurasi host terpisah. Menyembunyikan tombol salin bukan kontrol keamanan yang cukup. Jangan memberi server akun saat ini kunci CA.

Keputusan lain: satu atau beberapa perangkat per akun, pemulihan identitas, kebijakan akses offline setelah pencabutan, dan pemisahan role organisasi dari izin vault. Desain awal menyebut team = vault; grup lintas vault belum disepakati.

## Urutan kerja yang disarankan

1. **Rapikan operasi server** — belum ada batas login per IP di proxy (hanya batas global aplikasi), belum ada backup database terjadwal, dan restore backup belum pernah diuji. Jangan melakukan setup uji pada database produksi.
2. **Sesi desktop yang lebih panjang** — login desktop sudah ada (`client/src/account.rs`), tetapi JWT 1 jam memaksa login ulang tiap jam. Tambahkan sesi per perangkat yang bisa dicabut di `sync-server` sebelum fitur tim bergantung padanya. Kegagalan API tetap tidak boleh mengunci vault personal.
3. **Implementasikan akses tim sesuai keputusan di atas** — mulai dengan model otorisasi, migrasi berversi, tes lintas akun dan validasi keamanan sebelum memakai credential nyata. Syarat minimum: pengguna tanpa izin ditolak oleh backend, data personal tidak ikut sync, konflik tidak menimpa data tanpa persetujuan, perilaku pencabutan dapat dijelaskan dan diuji.

## Batas verifikasi

- Tes lokal pernah mencakup backend SSH dengan AsyncSSH, WebView macOS terinstrumentasi dan vault sementara, API akun serta Chrome dengan backend nyata. Lihat `docs/DEVELOPMENT.md` untuk reproduksi. Tes lokal bukan audit keamanan.
- Portal berjalan di satu VM Ubuntu 26.04 dengan systemd, Caddy dan sertifikat Let's Encrypt; dari luar hanya `/api/status` dan jalur TLS login desktop yang diperiksa. Tidak ada staging terpisah.
- Login desktop diuji otomatis terhadap portal lokal sementara (`tests/account.py`). Form login di UI belum punya tes otomatis.
- Belum dipastikan: izin clipboard macOS, aplikasi layar penuh seperti `vim`, beban output tinggi, putus jaringan berkepanjangan, total RAM termasuk WebKit, serta pemulihan bencana. Belum ada MFA, verifikasi mailbox, reset password terlupa, audit log anggota atau auto-lock desktop.
- Di luar MVP: SFTP, antarmuka port forwarding, snippets, mobile. Installer Windows, notarisasi macOS, paket macOS Intel dan paket Linux ARM belum dibuat.

## Berkas yang diserahkan

- `harbor-ssh-handoff.zip`: source dua crate, lockfile, tes, dokumentasi dan konfigurasi contoh. Tidak mencakup database, secret deployment, dependency hasil unduh atau hasil build.
- `harbor-accounts-ubuntu.tar.gz`: paket operasional backend saja, berisi dua binary Linux, checksum, installer dan panduan. Cocokkan checksum dengan `SHA256SUMS` yang diberikan terpisah. Jangan gunakan ZIP source lama sebagai acuan terkini.
- Lokasi asli pada Mac pemilik: `~/Documents/kerjaan/harbor-ssh/`. Jalur ini tidak wajib di komputer penerima.
