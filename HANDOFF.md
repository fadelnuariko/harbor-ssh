# Serah terima Harbor SSH

**Snapshot 29 Desember 2026 · 0.1.0 · untuk pengujian internal**

Tujuan: alternatif SSH desktop ringan untuk tim, dengan pengelolaan akses bersama yang di-host sendiri. Prioritas: stabilitas, konsumsi sumber daya rendah dan desain sederhana. Nama Harbor SSH masih nama kerja. Bahasa panel akun Indonesia; desktop Inggris.

## Yang bisa dipakai sekarang

- **Desktop macOS ARM64 (fase 1–1.5):** vault personal terenkripsi, tambah/edit/hapus host, tag dan pencarian, login SSH password atau private key, verifikasi fingerprint, terminal multi-tab, resize, disconnect, reconnect manual. Paket `.app` ditandatangani ad-hoc, belum dinotariskan.
- **Portal akun (fase 2A dan sebagian 2B):** satu organisasi per instalasi, setup owner, login, undangan sekali pakai, perubahan peran, penangguhan, aktivasi, ganti password, logout. Portal dan API berada dalam satu binary Rust. Tidak ada SMTP atau registrasi publik.
- **Belum tersedia:** login organisasi dari desktop, grup tim, izin per vault, sharing SSH, distribusi kunci, sync dan resolusi konflik. Portal tidak menerima private key SSH. Penangguhan akun web tidak memutus sesi SSH.

## Mulai kerja di sini

1. Ekstrak arsip source, masuk ke `harbor-ssh/`. Snapshot berasal dari folder lokal tanpa riwayat Git. Jadikan salinan bersih sebagai baseline di repositori privat milik tim bila disetujui. Jangan commit `target`, file `.env`, backup atau database.
2. Baca `README.md` dan `docs/DEVELOPMENT.md`. Jalankan tes REST terlebih dahulu; tidak perlu desktop untuk mengembangkan backend. Untuk UI desktop, build `client/ui` sebelum Cargo.
3. **Deployment ditangani pemilik proyek.** Tanyakan apakah `terminal.fadelnuariko.web.id` sudah aktif sebelum mengubah DNS atau proxy. Tidak ada konfirmasi deployment Ubuntu dalam snapshot ini. Hindari instalasi ulang bila sudah ada data. Panduan ada di `sync-server/README.md`.
4. Pastikan pilihan akses di bawah disetujui sebelum membuat migrasi. Jangan gunakan data pelanggan untuk tes. Jangan meminta master password atau kunci privat melalui chat.

## Keputusan produk yang masih terbuka

**Bolehkah perangkat anggota menerima credential SSH permanen?** Belum ada jawaban final. Ini menentukan pekerjaan berikutnya.

- **Boleh:** shared vault E2EE. Server hanya menyimpan ciphertext; perangkat anggota dapat mendekripsi dan berpotensi mengekspor rahasia. Untuk mencabut akses, rotasi credential pada host tujuan juga diperlukan. Baca `docs/SHARING.md`.
- **Tidak boleh:** tinjau SSH certificate berumur pendek atau gateway. Perlu otorisasi dan konfigurasi host terpisah. Menyembunyikan tombol salin bukan kontrol keamanan yang cukup. Jangan memberi server akun saat ini kunci CA.

Keputusan lain: satu atau beberapa perangkat per akun, pemulihan identitas, kebijakan akses offline setelah pencabutan, dan pemisahan role organisasi dari izin vault. Desain awal menyebut team = vault; grup lintas vault belum disepakati.

## Urutan kerja yang disarankan

1. **Validasi instalasi Ubuntu di staging** — jalankan tes binary Linux dengan database sementara, validasi HTTPS dan batas permintaan, pastikan port 8787 hanya lokal. Uji setup sekali, invite, login, suspend, restart serta restore backup di lingkungan terisolasi. Jangan melakukan setup uji pada database produksi.
2. **Hubungkan desktop ke API akun** — gunakan `docs/API.md`. Terima hanya HTTPS tepercaya di luar localhost; pisahkan password web dari master password. Uji token kedaluwarsa, logout dan kehilangan jaringan. Kegagalan API tidak boleh mengunci vault personal.
3. **Implementasikan akses tim sesuai keputusan di atas** — mulai dengan model otorisasi, migrasi berversi, tes lintas akun dan validasi keamanan sebelum memakai credential nyata. Syarat minimum: pengguna tanpa izin ditolak oleh backend, data personal tidak ikut sync, konflik tidak menimpa data tanpa persetujuan, perilaku pencabutan dapat dijelaskan dan diuji.

## Batas verifikasi

- Tes lokal pernah mencakup backend SSH dengan AsyncSSH, WebView macOS terinstrumentasi dan vault sementara, API akun serta Chrome dengan backend nyata. Lihat `docs/DEVELOPMENT.md` untuk reproduksi. Tes lokal bukan audit keamanan.
- Binary Linux x86_64 dan aarch64 berhasil dikompilasi silang. Belum diuji di Ubuntu dengan systemd, DNS, sertifikat TLS atau reverse proxy nyata. Installer bukan bukti deployment.
- Belum dipastikan: izin clipboard macOS, aplikasi layar penuh seperti `vim`, beban output tinggi, putus jaringan berkepanjangan, total RAM termasuk WebKit, serta pemulihan bencana. Belum ada MFA, verifikasi mailbox, reset password terlupa, audit log anggota atau auto-lock desktop.
- Di luar MVP: SFTP, antarmuka port forwarding, snippets, mobile. Distribusi Windows/Linux desktop belum dibuat.

## Berkas yang diserahkan

- `harbor-ssh-handoff.zip`: source dua crate, lockfile, tes, dokumentasi dan konfigurasi contoh. Tidak mencakup database, secret deployment, dependency hasil unduh atau hasil build.
- `harbor-accounts-ubuntu.tar.gz`: paket operasional backend saja, berisi dua binary Linux, checksum, installer dan panduan. Cocokkan checksum dengan `SHA256SUMS` yang diberikan terpisah. Jangan gunakan ZIP source lama sebagai acuan terkini.
- Lokasi asli pada Mac pemilik: `~/Documents/kerjaan/harbor-ssh/`. Jalur ini tidak wajib di komputer penerima.
