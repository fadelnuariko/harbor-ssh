# Harbor Accounts 0.1 — Ubuntu 22.04/24.04 LTS

Panel web & API satu organisasi untuk terminal.fadelnuariko.web.id. Layanan ini juga meneruskan server SSH yang dibagikan antar akun, tetapi hanya dalam bentuk ciphertext yang disegel di aplikasi desktop; lihat `docs/SHARING.md`. Jangan masukkan password SSH, master password vault, maupun private key ke panel web. Akun web terpisah dari akun Linux dan aplikasi desktop. Tidak ada SMTP, reset via email, MFA, atau verifikasi kepemilikan email. Kirim undangan lewat kanal privat dan konfirmasi identitas penerima. Batasi ke VPN/IP kantor bila memungkinkan.

## Instalasi dari arsip Ubuntu

Arahkan DNS A/AAAA domain ke server yang benar. Pastikan port localhost 8787 kosong. Buka 80/443 untuk HTTPS, jangan expose 8787. Installer tidak mengubah DNS, firewall, Nginx maupun Caddy. Gunakan akun sudo yang berwenang. Binary statis x86_64 dan aarch64 tersedia, tidak perlu Rust, Docker, Python atau Node untuk menjalankan layanan.

```bash
tar xzf harbor-accounts-ubuntu.tar.gz
cd harbor-accounts
sha256sum -c SHA256SUMS
sudo apt update
sudo apt install -y openssl curl ca-certificates
# Opsional sebelum instalasi: gunakan akun biasa, Python 3, DB tes sementara.
python3 accounts.py "./sync-server-$(uname -m)"
sudo bash install.sh
curl -fsS http://127.0.0.1:8787/api/status
```

Instalasi membuat user sistem `harbor-accounts`, secret acak terpisah, service systemd, dan data SQLite di `/var/lib/harbor-accounts/accounts.sqlite`. Jangan pakai user sistem yang sama untuk pekerjaan lain. Update: backup, lalu jalankan installer versi baru; secrets dan data yang ada dipertahankan, dan tabel baru ditambahkan otomatis saat layanan mulai. Status awal instalasi baru harus `{"configured":false}`; setelah update pada server yang sudah dipakai, statusnya tetap `{"configured":true}`.

## HTTPS — pilih satu

Jika sudah memakai reverse proxy atau panel hosting, buat satu virtual host `terminal.fadelnuariko.web.id` ke `http://127.0.0.1:8787` dan aktifkan TLS serta pengalihan HTTP ke HTTPS. Jangan install proxy kedua. Jangan log Authorization atau body request. Batasi permintaan endpoint login per IP.

**Nginx, situs baru**, hanya bila belum ada virtual host domain ini (periksa konfigurasi dan backup lebih dulu):

```bash
sudo apt install -y nginx certbot python3-certbot-nginx
sudo install -m 644 terminal.nginx /etc/nginx/sites-available/harbor-accounts
sudo ln -s /etc/nginx/sites-available/harbor-accounts /etc/nginx/sites-enabled/harbor-accounts
sudo nginx -t && sudo systemctl reload nginx
sudo certbot --nginx --redirect -d terminal.fadelnuariko.web.id
curl -fsS https://terminal.fadelnuariko.web.id/api/status
```

**Caddy**: gabungkan blok `Caddyfile` ke konfigurasi aktif, validasi `sudo caddy validate --config /etc/caddy/Caddyfile` lalu `sudo systemctl reload caddy`. Tambahkan pembatasan per IP di sisi proxy/firewall. Aplikasi juga memiliki batas global 60 operasi autentikasi/menit, dua pekerja Argon2 sekaligus. Batas global dapat mengganggu akses semua orang saat terjadi lonjakan.

## Registrasi dan anggota

1. Setelah HTTPS valid, ambil hanya kode bootstrap secara privat: `sudo awk -F= '$1=="HARBOR_SETUP"{print $2}' /etc/harbor-accounts/secrets.env`. Jangan bagikan file env atau JWT secret.
2. Buka https://terminal.fadelnuariko.web.id lalu buat organisasi dan pemilik pertama. Simpan sandi unik minimal 12 karakter di password manager. Registrasi owner berikutnya ditolak. Sesudah sukses, hapus baris HARBOR_SETUP dengan `sudoedit /etc/harbor-accounts/secrets.env`, pertahankan HARBOR_JWT, lalu `sudo systemctl restart harbor-accounts`.
3. Masukkan email rekan, buat undangan, salin tautan sekali tampil, kirim pribadi. Berlaku 24 jam sekali pakai, terikat email. Tautan hilang? Cabut dan buat ulang. Rekan membuka tautan dan membuat password sendiri; setelah itu akunnya langsung aktif dan halaman hanya menampilkan petunjuk masuk di aplikasi desktop. Form “Ubah kata sandi” terlipat dan tidak wajib diisi. Pemegang link yang tahu email bisa mendaftar; link bukan verifikasi mailbox.
4. Owner dapat mengubah peran dan menangguhkan admin/anggota. Admin hanya mengelola anggota biasa dan undangan. Akun ditangguhkan tidak bisa login; perubahan peran membatalkan sesi. Logout dan ganti password membatalkan seluruh token akun. Sesi JWT 1 jam, hanya di memori browser, refresh halaman perlu login lagi. Aplikasi desktop memakai sesi perangkat (tabel `sessions`, hanya digest yang disimpan) yang bertahan 30 hari sejak pemakaian terakhir dan tidak berakhir oleh Logout di portal; ganti password, penangguhan atau perubahan peran mengakhirinya. Penangguhan bukan pencabutan akses ke mesin SSH.
5. Bagian “Akses server” menampilkan server mana yang dibagikan ke akun mana dan menyediakan tombol cabut. Owner dan admin melihat semua bagian; akun lain hanya yang ia bagikan sendiri. Setiap akun dapat membagikan server miliknya dari aplikasi desktop, kepada akun yang sudah pernah masuk di aplikasi desktop; hanya pengirim yang dapat mengubahnya, sedangkan pengirim, owner dan admin dapat mencabutnya. Panel tidak pernah menerima alamat maupun credential; label server terlihat oleh server. Menangguhkan akun menghapus semua bagian untuk akun itu. Mencabut tidak menghapus yang sudah diterima perangkat anggota: ganti password atau authorized key di mesin SSH tersebut.

## Operasi

```bash
sudo systemctl status harbor-accounts
sudo journalctl -u harbor-accounts -n 60 --no-pager
sudo apt install -y sqlite3
sudo install -d -m 700 /var/backups/harbor-accounts
sudo sqlite3 /var/lib/harbor-accounts/accounts.sqlite ".backup '/var/backups/harbor-accounts/accounts-$(date +%F-%H%M%S).sqlite'"
```

Lindungi backup, simpan salinan terenkripsi di lokasi lain. Rotasi JWT secret dengan nilai baru `openssl rand -hex 32` dan restart untuk membatalkan semua sesi setelah restore. Jangan menimpa DB saat service aktif. Batasi akses log dan file env. Belum diaudit untuk penggunaan publik.

## Source workspace (arsip terpisah)

Dari root workspace: `cargo build --locked -p sync-server`, `python3 sync-server/tests/accounts.py target/debug/sync-server`, tes UI dengan Chrome dan `uv run --with playwright python sync-server/tests/ui.py target/debug/sync-server`. Untuk build Ubuntu native gunakan `cargo build --locked --release -p sync-server` (Rust stable terbaru, build-essential). Cross build Mac opsional `bash sync-server/deploy/cross.sh`. Panel tersemat di executable. Skema aktif `accounts.sql`; `schema.sql` hanyalah rancangan sharing lama, jangan dijalankan. API JSON: GET /api/status; POST /api/setup, /api/join, /api/login; dengan Bearer GET /api/me, /api/members, /api/invites; POST /api/invite, /api/revoke, /api/member, /api/password, /api/logout. Berbagi: GET /api/devices, /api/shares, /api/access; POST /api/device, /api/share, /api/unshare. Contoh payload di tests/accounts.py.
