# Shared Vault dan E2EE — usulan, bukan fitur aktif

**Status: belum disetujui, belum diimplementasikan, belum ditinjau secara kriptografis.** Jangan mengirim credential SSH ke API akun. Jangan menganggap keanggotaan organisasi memberi izin SSH.

## Pilihan yang menentukan arsitektur

Shared Vault adalah koleksi host dan credential yang diberikan kepada kelompok berizin. E2EE berarti perangkat mengenkripsi sebelum upload dan penerima yang berhak mendekripsi secara lokal. HTTPS tetap wajib. Server masih dapat melihat metadata seperti identitas akun, waktu akses dan ukuran record. Endpoint yang dikuasai pihak lain tidak terlindungi oleh E2EE.

Bila anggota **tidak boleh menerima rahasia permanen**, hentikan jalur distribusi credential. Evaluasi sertifikat SSH berumur singkat atau gateway dengan identitas per anggota dan kebijakan host. Sertifikat yang diterbitkan dan sesi aktif memerlukan aturan pencabutan sendiri. Tombol “Connect Only” saja tidak memenuhi syarat ini.

## Jika distribusi credential disetujui

1. Pisahkan password login, master password lokal, identitas perangkat dan kunci vault. Buat identitas enkripsi X25519 dan tanda tangan Ed25519 di perangkat. Simpan kunci privat di vault terenkripsi. Tentukan mekanisme pendaftaran perangkat baru dan recovery sebelum rilis. Mulai dari satu identitas perangkat per akun bila disetujui.
2. Verifikasi fingerprint pemilik dan anggota melalui kanal independen; jangan percaya direktori kunci server begitu saja. Usulan: daftar anggota dan role bertanda tangan dari admin yang sudah dipercaya, menyertakan identitas tim, epoch, public key dan digest versi sebelumnya. Perangkat offline membutuhkan riwayat perubahan yang dapat diverifikasi.
3. Admin membuat kunci acak 32 byte per epoch. Bungkus untuk setiap penerima terverifikasi melalui implementasi HPKE RFC 9180 yang teruji (X25519/HKDF-SHA256/AES-GCM). Ikat penerima, fingerprint, tim, epoch dan digest daftar anggota; autentikasi pengirim dan verifikasi konteks sebelum membuka. Jangan merancang algoritma sendiri.
4. Enkripsi seluruh record host sebelum upload dengan AES-256-GCM, nonce unik per kunci dan metadata autentikasi yang menyertakan versi format, ID tim, ID item, epoch, versi serta tanda penghapusan. Tandatangani header dan ciphertext dengan encoding kanonis. Server menegakkan role, klien juga memverifikasi tanda tangan penulis. Pin SSH lokal dan data personal tidak ikut sync.
5. Push membawa `base_version` (0 untuk item baru). Transaksi atomik memeriksa role, epoch dan versi, lalu memperbarui versi dan urutan tim. Konflik → HTTP 409, pertahankan draf lokal sampai diputuskan pengguna. Pull berdasarkan cursor urutan; verifikasi sebelum memperbarui cache dan cursor secara atomik. Tombstone harus terautentikasi. Perubahan offline tersimpan terenkripsi di outbox. Tentukan batas offline, retensi tombstone dan perlindungan replay/rollback. Server bisa menahan pembaruan.
6. Saat akses dicabut: bekukan penulisan, naikkan epoch, buat kunci baru, enkripsi ulang data dan bagikan hanya kepada anggota tersisa. Commit roster, envelope dan record secara atomik. Tolak epoch lama. Purge cache ketika perangkat terhubung kembali bukan jaminan penghapusan salinan lama. Rotasi password/authorized keys dan akhiri sesi pada host tujuan secara terpisah.

## Ketidaksesuaian skema yang harus diselesaikan

- [Skema akun aktif](../sync-server/accounts.sql) memakai `accounts`, sedangkan [draf server](../sync-server/schema.sql) memakai `users`. Jangan membuat penyimpanan login kedua. Rancang migrasi dari ID akun yang sudah ada, termasuk perangkat dan histori roster.
- [Draf cache](../client/team-cache.sql) menyimpan `teams`, `team_items` dan `outbox`. Pisahkan cache per server dan akun. Tidak boleh mencampur dengan `personal.sqlite` tanpa desain migrasi.
- Draf awal memakai satu tim per vault dengan admin/reader. Model grup lintas vault, Manager/Editor/Connect Only dan hak owner masih harus diputuskan. Role web saat ini bukan role dekripsi.

Sebelum produksi, uji minimal dua perangkat, perubahan bersamaan, penggantian perangkat, anggota keluar saat offline, pemulihan backup dan penolakan perubahan tanpa hak. Lakukan review keamanan independen.
