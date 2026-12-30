# Berbagi akses SSH dan E2EE

**Status: rancangan tahap 1 disetujui pemilik dan sedang dibangun. Belum ditinjau secara kriptografis oleh pihak independen.** Jangan mengirim credential SSH dalam bentuk terbaca ke API akun. Jangan menganggap keanggotaan organisasi memberi izin SSH.

## Pilihan yang menentukan arsitektur

Berbagi akses berarti host dan credential diberikan kepada akun yang dipilih. E2EE berarti perangkat mengenkripsi sebelum upload dan penerima yang berhak mendekripsi secara lokal. HTTPS tetap wajib. Server masih dapat melihat metadata seperti identitas akun, waktu akses dan ukuran record. Endpoint yang dikuasai pihak lain tidak terlindungi oleh E2EE.

Bila anggota **tidak boleh menerima rahasia permanen**, hentikan jalur distribusi credential. Evaluasi sertifikat SSH berumur singkat atau gateway dengan identitas per anggota dan kebijakan host. Sertifikat yang diterbitkan dan sesi aktif memerlukan aturan pencabutan sendiri. Tombol “Connect Only” saja tidak memenuhi syarat ini.

Pemilik memilih distribusi credential terenkripsi dan menerima konsekuensinya: anggota yang pernah menerima sebuah server memegang credential-nya, sehingga mencabut akses baru tuntas setelah password atau authorized key di server tujuan diganti.

## Tahap 1: berbagi per server ke akun terpilih

Tahap 1 sengaja lebih kecil daripada rancangan tim di bawah. Tidak ada kunci tim, epoch, maupun roster bertanda tangan; setiap server dibungkus langsung untuk tiap penerima.

1. **Identitas perangkat.** Satu pasangan kunci X25519 per akun, dibuat di aplikasi desktop saat pertama kali masuk. Kunci privat disimpan di dalam vault personal terenkripsi dan tidak pernah dikirim. Kunci publik (32 byte) didaftarkan ke server. Mengganti kunci (misalnya setelah vault hilang) menghapus semua bagian yang ditujukan ke akun itu; pengirimnya harus membagikan ulang.
2. **Pembungkusan.** Setiap akun aktif dapat membagikan host miliknya sendiri dari aplikasi desktop kepada akun lain di organisasi yang sama. Record host (label, alamat, port, username, jenis, rahasia, passphrase) diserialisasi lalu disegel satu kali untuk setiap penerima dengan HPKE RFC 9180 memakai crate `hpke`: DHKEM(X25519, HKDF-SHA256), HKDF-SHA256, AES-256-GCM, mode Auth dengan kunci pengirim. `info` berisi penanda format `harbor-ssh share v1`. Data autentikasi mengikat ID bagian, versi, ID akun pengirim dan ID akun penerima, sehingga segel tidak dapat dipindahkan ke bagian, versi atau penerima lain. Tidak ada algoritma buatan sendiri.
3. **Yang disimpan server.** Per bagian: ID, label tampilan, akun pengirim, kunci publik pengirim saat menyegel, versi dan waktu. Per penerima: ciphertext. Server tidak pernah menerima alamat, username, password, private key maupun passphrase dalam bentuk terbaca.
4. **Label terlihat oleh server.** Panel web perlu menampilkan “server mana untuk akun mana”, sehingga label tampilan disimpan tanpa enkripsi. Beri nama yang tidak membocorkan hal sensitif.
5. **Otorisasi.** Server menegakkan: setiap akun aktif dapat membuat bagian; hanya pengirimnya yang dapat mengganti isi atau daftar penerima sebuah bagian; pengirim, pemilik atau admin dapat mencabutnya; setiap akun hanya dapat mengambil ciphertext miliknya sendiri; akun nonaktif tidak mendapat apa pun dan bagian untuknya dihapus. Satu akun paling banyak memegang 200 bagian (HTTP 429 bila terlampaui). Penulisan membawa versi dasar; ketidakcocokan menghasilkan HTTP 409.
6. **Panel web.** Hanya menampilkan tabel server → akun dan tombol cabut. Pemilik dan admin melihat semua bagian; akun lain hanya yang ia kirim sendiri. Panel tidak dapat membuat bagian karena tidak boleh melihat credential.
7. **Di perangkat penerima.** Server bersama tampil di daftar yang sama dengan host pribadi, ditandai ikon “Shared with you” dan nama pengirim. Record-nya tidak ditulis ke `personal.sqlite` dan ditampilkan hanya setelah segel serta konteksnya terverifikasi; record yang gagal diverifikasi disembunyikan dan dihitung. Vault personal tetap berfungsi tanpa akun dan tanpa jaringan.
8. **Kategori bersifat lokal.** Pengelompokan host adalah preferensi tiap pengguna. Kategori disimpan di vault personal terenkripsi (ID host → nama), tidak ikut disegel, tidak dikirim ke server, dan tidak terlihat oleh pengirim maupun penerima lain. Kategori juga dapat dipasang pada server bersama; yang tersimpan hanya ID bagian dan nama kategorinya.

### Batas tahap 1 yang harus diketahui

- **Kepercayaan pada direktori kunci.** Kunci publik penerima dan pengirim diambil dari server. Server yang jahat atau diretas dapat menukar kunci dan membaca bagian berikutnya. Aplikasi menampilkan fingerprint kunci agar dapat dicocokkan lewat kanal lain; verifikasi ini belum dipaksakan.
- **Pencabutan.** Mencabut menghapus ciphertext di server dan dari daftar penerima saat perangkatnya tersambung lagi. Itu bukan jaminan salinan lama terhapus. Ganti password/authorized key di server tujuan.
- **Tidak ada kerahasiaan ke depan.** Bila kunci privat perangkat bocor, ciphertext lama yang pernah direkam dapat dibuka.
- **Server dapat menahan atau memutar ulang.** Server dapat menyembunyikan pembaruan atau menyajikan kembali versi lama yang pernah sah untuk penerima yang sama. Klien belum mendeteksi hal ini.
- **Tidak tersimpan di perangkat penerima.** Server bersama hanya ada di memori selama masuk ke akun; tanpa jaringan atau setelah sesi berakhir, daftar itu kosong. Yang tersimpan di vault hanyalah sesi perangkat, sehingga setelah vault dibuka daftar itu diambil ulang dari server. Host key server tetap disematkan di vault personal.
- **Satu perangkat per akun.** Perangkat kedua belum didukung.
- **Setiap anggota dapat menyebarkan credential.** Tidak ada persetujuan admin sebelum sebuah host dibagikan. Pemilik dan admin dapat melihat label serta penerimanya di panel web dan mencabutnya, tetapi tidak dapat mencegahnya lebih dulu.
- **Menghapus host yang sedang dibagikan** juga menarik bagiannya. Bila server akun tidak terjangkau, pengguna boleh tetap menghapus; bagian itu lalu tetap ada sampai dicabut dari panel web.
- **Kategori server bersama yang sudah hilang** tetap tersimpan di vault sampai diganti; belum ada pembersihan otomatis.

## Rancangan lanjutan (belum dibangun)

Berlaku bila kelak diperlukan vault tim dengan banyak item dan banyak perangkat.

1. Pisahkan password login, master password lokal, identitas perangkat dan kunci vault. Buat identitas enkripsi X25519 dan tanda tangan Ed25519 di perangkat. Simpan kunci privat di vault terenkripsi. Tentukan mekanisme pendaftaran perangkat baru dan recovery sebelum rilis.
2. Verifikasi fingerprint pemilik dan anggota melalui kanal independen; jangan percaya direktori kunci server begitu saja. Usulan: daftar anggota dan role bertanda tangan dari admin yang sudah dipercaya, menyertakan identitas tim, epoch, public key dan digest versi sebelumnya. Perangkat offline membutuhkan riwayat perubahan yang dapat diverifikasi.
3. Admin membuat kunci acak 32 byte per epoch. Bungkus untuk setiap penerima terverifikasi melalui implementasi HPKE RFC 9180 yang teruji (X25519/HKDF-SHA256/AES-GCM). Ikat penerima, fingerprint, tim, epoch dan digest daftar anggota; autentikasi pengirim dan verifikasi konteks sebelum membuka. Jangan merancang algoritma sendiri.
4. Enkripsi seluruh record host sebelum upload dengan AES-256-GCM, nonce unik per kunci dan metadata autentikasi yang menyertakan versi format, ID tim, ID item, epoch, versi serta tanda penghapusan. Tandatangani header dan ciphertext dengan encoding kanonis. Server menegakkan role, klien juga memverifikasi tanda tangan penulis. Pin SSH lokal dan data personal tidak ikut sync.
5. Push membawa `base_version` (0 untuk item baru). Transaksi atomik memeriksa role, epoch dan versi, lalu memperbarui versi dan urutan tim. Konflik → HTTP 409, pertahankan draf lokal sampai diputuskan pengguna. Pull berdasarkan cursor urutan; verifikasi sebelum memperbarui cache dan cursor secara atomik. Tombstone harus terautentikasi. Perubahan offline tersimpan terenkripsi di outbox. Tentukan batas offline, retensi tombstone dan perlindungan replay/rollback. Server bisa menahan pembaruan.
6. Saat akses dicabut: bekukan penulisan, naikkan epoch, buat kunci baru, enkripsi ulang data dan bagikan hanya kepada anggota tersisa. Commit roster, envelope dan record secara atomik. Tolak epoch lama. Purge cache ketika perangkat terhubung kembali bukan jaminan penghapusan salinan lama. Rotasi password/authorized keys dan akhiri sesi pada host tujuan secara terpisah.

## Skema

- Tahap 1 memakai tabel `devices`, `shares` dan `grants` di [skema akun aktif](../sync-server/accounts.sql), merujuk ID `accounts` yang sudah ada. Tidak ada penyimpanan login kedua.
- [Draf server](../sync-server/schema.sql) (`users`, `teams`, …) dan [draf cache](../client/team-cache.sql) (`teams`, `team_items`, `outbox`) hanya milik rancangan lanjutan dan tidak dipakai tahap 1. Bila kelak dipakai: pisahkan cache per server dan akun, jangan campur dengan `personal.sqlite` tanpa desain migrasi.
- `CREATE TABLE IF NOT EXISTS` cukup untuk menambah tabel baru, tetapi bukan mekanisme migrasi. Perubahan kolom pada tabel yang sudah berisi data memerlukan migrasi tersendiri.
- Semua role web boleh membagikan host miliknya; role (pemilik, admin) hanya menentukan siapa yang melihat dan boleh mencabut bagian akun lain. Model grup lintas vault dan Manager/Editor/Connect Only belum diputuskan.

Sebelum dipakai untuk server penting, uji minimal dua perangkat, perubahan bersamaan, penggantian perangkat, anggota keluar saat offline, pemulihan backup dan penolakan perubahan tanpa hak. Lakukan review keamanan independen.
