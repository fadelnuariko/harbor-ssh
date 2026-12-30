# Serah terima Harbor SSH

**Snapshot 29 Desember 2026 · 0.1.0 · untuk pengujian internal**

Tujuan: alternatif SSH desktop ringan untuk tim, dengan pengelolaan akses bersama yang di-host sendiri. Prioritas: stabilitas, konsumsi sumber daya rendah dan desain sederhana. Nama Harbor SSH masih nama kerja. Bahasa panel akun Indonesia; desktop Inggris.

## Yang bisa dipakai sekarang

- **Desktop macOS ARM64 (fase 1–1.5):** vault personal terenkripsi, tambah/edit/hapus host, tag, kategori lokal dan pencarian, login SSH password atau private key, verifikasi fingerprint, terminal multi-tab, resize, disconnect, reconnect manual. Paket `.app` ditandatangani ad-hoc, belum dinotariskan.
- **Portal akun (fase 2A dan sebagian 2B):** satu organisasi per instalasi, setup owner, login, undangan sekali pakai, perubahan peran, penangguhan, aktivasi, ganti password, logout. Portal dan API berada dalam satu binary Rust. Tidak ada SMTP atau registrasi publik.
- **Login desktop ke portal:** opsional, terpisah dari unlock vault. Setelah login sekali, sesi perangkat disimpan di vault terenkripsi sehingga membuka vault sudah cukup untuk masuk lagi; sesi berakhir setelah 30 hari tidak dipakai, saat Sign out, atau saat password diganti, akun ditangguhkan atau perannya diubah. Perlu server dengan endpoint `/api/session/*`; terhadap server lama sesi tetap 1 jam.
- **Paket desktop lain:** `.deb` Ubuntu x86_64 dan `.exe` Windows x64 dibangun oleh `.github/workflows/desktop.yml`. CI hanya membuktikan aplikasi menyala; UI-nya belum pernah diuji di kedua platform.
- **Berbagi server (tahap 1, baru, belum dipakai dengan data nyata):** setiap akun aktif membagikan host miliknya ke akun terpilih dari desktop; record disegel dengan HPKE untuk perangkat tiap penerima dan portal hanya menyimpan ciphertext serta label. Hanya pengirim yang dapat mengubah bagiannya; pengirim, owner dan admin dapat mencabutnya. Panel web menampilkan server → akun dan tombol cabut (owner/admin melihat semua, akun lain miliknya sendiri). Di desktop, host pribadi dan server bersama tampil dalam satu daftar dengan ikon asal, dikelompokkan menurut kategori yang hanya tersimpan di vault pengguna. Penerima harus pernah masuk di desktop dan harus sedang masuk untuk melihat server bersama. Batasnya ada di `docs/SHARING.md`. **Server produksi masih memakai aturan lama (hanya owner/admin yang dapat membagikan) sampai diperbarui ke versi ini.**
- **Belum tersedia:** grup tim, izin per vault, banyak perangkat per akun, akses offline ke server bersama, sync vault personal. Portal tidak menerima credential SSH terbaca. Penangguhan akun web dan pencabutan bagian tidak memutus sesi SSH dan tidak menghapus credential yang sudah diterima.

## Mulai kerja di sini

1. Clone `git@github.com:fadelnuariko/harbor-ssh.git`. Repositori ini publik. Jangan commit `target`, file `.env`, backup, database atau secret apa pun.
2. Baca `README.md` dan `docs/DEVELOPMENT.md`. Jalankan tes REST terlebih dahulu; tidak perlu desktop untuk mengembangkan backend. Untuk UI desktop, build `client/ui` sebelum Cargo.
3. **Deployment ditangani pemilik proyek.** Portal aktif di `https://terminal.fadelnuariko.web.id` di belakang Caddy dan sudah berisi akun owner. Jangan instal ulang atau menjalankan setup uji di sana. Panduan ada di `sync-server/README.md`.
4. Pastikan pilihan akses di bawah disetujui sebelum membuat migrasi. Jangan gunakan data pelanggan untuk tes. Jangan meminta master password atau kunci privat melalui chat.

## Keputusan produk

**Bolehkah perangkat anggota menerima credential SSH permanen?** Pemilik memutuskan **boleh**: berbagi E2EE per server. Server hanya menyimpan ciphertext; perangkat anggota dapat mendekripsi dan berpotensi mengekspor rahasia. Untuk mencabut akses, rotasi credential pada host tujuan juga diperlukan. Baca `docs/SHARING.md`. Bila kelak anggota tidak boleh memegang rahasia permanen, tinjau SSH certificate berumur pendek atau gateway; jangan memberi server akun saat ini kunci CA.

Masih terbuka: beberapa perangkat per akun, pemulihan identitas setelah vault hilang (saat ini: ganti kunci lalu pengirim membagikan ulang), persetujuan admin sebelum anggota membagikan, verifikasi fingerprint kunci yang dipaksakan, akses offline, dan grup lintas server.

## Urutan kerja yang disarankan

1. **Rapikan operasi server** — belum ada batas login per IP di proxy (hanya batas global aplikasi), belum ada backup database terjadwal, dan restore backup belum pernah diuji. Jangan melakukan setup uji pada database produksi.
2. **Kelola sesi perangkat** — sesi perangkat sudah ada, tetapi belum ada daftar perangkat di portal: pemilik akun hanya bisa mengakhiri semuanya dengan ganti password, dan owner/admin dengan menangguhkan akun. Tombol “Keluar” di portal tidak mengakhiri sesi desktop. Tambahkan daftar dan pencabutan per perangkat.
3. **Uji berbagi dengan dua orang sungguhan sebelum credential penting** — dialog berbagi dan daftar gabungan (host pribadi + server bersama) baru diuji oleh skrip di macOS, belum oleh manusia dan belum di Ubuntu/Windows. Lalu: review keamanan independen, verifikasi fingerprint yang dipaksakan, deteksi versi lama yang disajikan ulang oleh server.

## Batas verifikasi

- Tes lokal pernah mencakup backend SSH dengan AsyncSSH, WebView macOS terinstrumentasi dan vault sementara, API akun serta Chrome dengan backend nyata. Lihat `docs/DEVELOPMENT.md` untuk reproduksi. Tes lokal bukan audit keamanan.
- Portal berjalan di satu VM Ubuntu 26.04 dengan systemd, Caddy dan sertifikat Let's Encrypt; dari luar hanya `/api/status` dan jalur TLS login desktop yang diperiksa. Tidak ada staging terpisah.
- Login desktop dan alur berbagi diuji otomatis terhadap portal lokal sementara (`tests/account.py`) di tingkat Rust. Form login, dialog berbagi dan daftar server bersama di UI diuji otomatis hanya di macOS lewat `tests/native.py` (dijalankan lokal, tidak di CI) dan belum pernah dipakai manusia; di Ubuntu dan Windows belum diuji sama sekali. Kriptografinya memakai pustaka HPKE standar tetapi belum ditinjau pihak independen.
- Belum dipastikan: menu klik kanan terminal dan clipboard di Ubuntu (X11/Wayland) dan Windows, serta dengan mouse sungguhan (baru diuji skrip di macOS); blok perintah hanyalah perkiraan dari penekanan Enter; aplikasi layar penuh seperti `vim`, beban output tinggi, putus jaringan berkepanjangan, total RAM termasuk WebKit, serta pemulihan bencana. Belum ada MFA, verifikasi mailbox, reset password terlupa, audit log anggota atau auto-lock desktop.
- Di luar MVP: SFTP, antarmuka port forwarding, snippets, mobile. Installer Windows, notarisasi macOS, paket macOS Intel dan paket Linux ARM belum dibuat.

## Berkas yang diserahkan

- `harbor-ssh-handoff.zip`: source dua crate, lockfile, tes, dokumentasi dan konfigurasi contoh. Tidak mencakup database, secret deployment, dependency hasil unduh atau hasil build.
- `harbor-accounts-ubuntu.tar.gz`: paket operasional backend saja, berisi dua binary Linux, checksum, installer dan panduan. Cocokkan checksum dengan `SHA256SUMS` yang diberikan terpisah. Jangan gunakan ZIP source lama sebagai acuan terkini.
- Lokasi asli pada Mac pemilik: `~/Documents/kerjaan/harbor-ssh/`. Jalur ini tidak wajib di komputer penerima.
