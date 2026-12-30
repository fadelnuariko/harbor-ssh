# Build, tes dan rilis lokal

Semua perintah berawal dari root workspace. Gunakan Rust stable via rustup, Cargo dan toolchain C. Jika perlu `export PATH="$HOME/.cargo/bin:$PATH"`. Jangan menghapus lockfile. Build web admin tidak memerlukan npm; build desktop memerlukannya.

## Portal akun lokal

Gunakan Bash atau Zsh. Contoh berikut membuat database di direktori sementara yang baru dan menampilkan hanya kode setup lokal. Simpan jalur direktori bila ingin memeriksa hasil tes. Jangan gunakan secret ini untuk server produksi.

```bash
cargo build --locked -p sync-server
(
  set -eu
  bin="$PWD/target/debug/sync-server"
  data=$(mktemp -d)
  cd "$data"
  export HARBOR_PORT=8787
  export HARBOR_JWT=$(openssl rand -hex 32)
  export HARBOR_SETUP=$(openssl rand -hex 32)
  printf 'Data uji: %s\nKode setup lokal: %s\n' "$data" "$HARBOR_SETUP"
  "$bin"
)
```

Buka `http://127.0.0.1:8787/`. Buat owner uji, undang akun kedua, buka link di jendela privat. Keluar dengan Ctrl+C. Menjalankan ulang contoh menghasilkan instalasi baru. API hanya bind ke loopback. `HARBOR_JWT` wajib stabil untuk mempertahankan sesi lintas restart; `HARBOR_SETUP` wajib sebelum organisasi ada. Keduanya harus berbeda dan masing-masing minimal 32 byte. SQLite dibuat relatif terhadap working directory proses, bukan lokasi binary. Jika muncul setup lagi setelah restart, periksa direktori dan izin sebelum membuat akun baru.

## Desktop macOS

Siapkan Xcode Command Line Tools, Rust, Node.js 22.12+ dan npm. Gunakan [prasyarat Tauri v2](https://v2.tauri.app/start/prerequisites/). Build awal perlu internet untuk dependency.

```bash
npm --prefix client/ui ci
npm --prefix client/ui run build
cargo run --locked -p client
```

Frontend dibaca dari `client/ui/dist`, bukan server dev. Build ulang frontend setiap selesai mengubah TS/CSS. Jika `generate_context!` gagal menemukan aset, cek langkah npm dan `client/icons/icon.png`.

## Tes yang dapat diulang

Gunakan Python 3.11+, `uv` dan Chrome untuk tes browser. Semua tes berikut menggunakan fixture lokal. Jalankan build desktop di atas dahulu untuk tes workspace.

```bash
cargo fmt --all --check
cargo test --locked --workspace
npm --prefix client/ui test
python3 tests/schema.py
cargo build --locked -p sync-server
python3 sync-server/tests/accounts.py target/debug/sync-server
python3 tests/account.py
uv run --with playwright python sync-server/tests/ui.py target/debug/sync-server
uv run --with bcrypt --with asyncssh==2.25.0 python tests/loopback.py
python3 tests/openssh.py
uv run --with asyncssh==2.25.0 python tests/native.py
```

- `cargo test` melewati `loopback` secara sengaja; skrip Python menjalankannya terhadap server SSH sementara, tanpa menyalakan sshd sistem. Mencakup password, private key terenkripsi, PTY, resize dan Unicode.
- `tests/openssh.py` menyalakan `sshd` OpenSSH sementara di loopback sebagai user saat ini (port acak, kunci sementara, tanpa root dan tanpa menyentuh sshd sistem), lalu membuka shell sungguhan lewat klien dengan private key. Tes ini ada karena fixture `asyncssh` tidak mengirim penyesuaian window sebelum membalas permintaan PTY/shell seperti OpenSSH. Hanya macOS dan Linux; login password terhadap OpenSSH tidak tercakup.
- `tests/schema.py` hanya memeriksa struktur draf SQL tim. Lulus bukan bukti fitur sync sudah ada.
- `accounts.py` menguji setup, otorisasi, undangan, penangguhan, token, ganti password, sesi perangkat (buka, perbarui, tutup, bertahan setelah logout, berakhir oleh ganti password dan penangguhan, batas 10), endpoint berbagi (izin, anggota membagikan miliknya, hanya pengirim yang mengganti, batas 200 bagian, konflik versi, kunci basi, pencabutan, penangguhan), restart dan pemeriksaan sederhana terhadap data yang tersimpan. `ui.py` membuka Chrome headless dengan backend lokal asli, termasuk halaman anggota baru setelah menerima undangan, ganti password, tabel akses server dan tombol cabut.
- `tests/account.py` menyalakan portal akun sementara di loopback lalu menjalankan tes Rust `account::tests::live`: login desktop berhasil, password salah, server tak terjangkau, pembaruan token lewat sesi perangkat, masuk kembali dari sesi tersimpan dan keluar di satu perangkat saja; dengan `HARBOR_OLD_SERVER=<binary server lama>` juga login ke server tanpa sesi perangkat; lalu `team::tests::live` dengan dua akun dan dua vault sementara: pendaftaran kunci, berbagi, menerima dan membuka, penolakan di perangkat lain, pembaruan, penggantian kunci dan penarikan. Penyegelan sendiri diuji tanpa jaringan di `share::tests`. Jalur TLS diuji terpisah terhadap server HTTPS nyata dengan `TEST_TLS_URL=https://<server> cargo test --locked -p client account::tests::tls -- --ignored --exact`; tes ini mengirim satu percobaan login yang sengaja salah. Form login dan dialog berbagi di UI desktop hanya diuji oleh `native.py` di macOS; tidak ada tes UI otomatis di CI, Ubuntu maupun Windows.
- `native.py` khusus macOS dengan sesi GUI. Skrip membuat salinan terinstrumentasi, app ID dan vault sementara. `native.ts` menguji alur login gagal/berhasil, pin, input-output, menu klik kanan terminal (blok perintah, salin, tempel, copy on select lewat clipboard sistem; isi clipboard dipulihkan sesudahnya), resize, dua tab, disconnect, reconnect dan buka ulang. Setelah itu, dengan portal akun sementara dan dua vault terpisah: anggota masuk (kunci perangkat terdaftar), owner membagikan (tahap-tahap berikutnya masuk kembali hanya dengan membuka vault, tanpa password akun, kecuali setelah Sign out) host lewat dialog, anggota melihatnya di daftar yang sama dengan tanda “Shared with you”, memberinya kategori lokal dan tersambung SSH, keluar mengosongkan daftar, owner menarik bagian, daftar anggota kosong lagi; lalu anggota membagikan host miliknya dan owner melihatnya tergabung dengan host pribadinya. Tahap pertama juga memeriksa lebar kolom port, tinggi pilihan autentikasi, kategori dan lipatan grupnya, pilihan kategori (pilih atau ketik nama baru) serta memindahkan host antar kategori dengan menyeret. Penyeretan diuji dengan pointer event buatan skrip, bukan mouse sungguhan. Instrumentasi tidak disertakan pada aplikasi rilis.
- Uji manual tersisa: verifikasi pin melalui admin host uji, `tty`, `stty size`, clipboard, dua tab, `vim`, putus jaringan kemudian reconnect, dan beban output panjang. Catat memori proses WebKit juga. Jangan gunakan credential produksi.

## Packaging

- macOS: `python3 tests/package.py` lalu `open "target/release/Harbor SSH.app"`. Arsip berada di `target/Harbor-SSH-macOS-arm64.zip`. Script memberi nama ARM64; gunakan Mac Apple Silicon. Tidak dinotariskan, jangan menonaktifkan Gatekeeper.
- Ubuntu desktop: di mesin Ubuntu dengan `build-essential pkg-config libwebkit2gtk-4.1-dev`, jalankan `npm --prefix client/ui ci` lalu `python3 tests/deb.py`. Hasil `target/harbor-ssh_<versi>_<arsitektur>.deb`, pasang dengan `sudo apt install ./harbor-ssh_*.deb`. Workflow `.github/workflows/desktop.yml` membangun paket ini dan arsip macOS, lalu memeriksa bahwa binary terpasang dapat dijalankan. Belum ada uji UI di Linux.
- Windows desktop: di Windows dengan MSVC Build Tools dan WebView2, jalankan `npm --prefix client/ui ci`, `npm --prefix client/ui run build`, lalu `cargo build --locked --release -p client`. Hasil `target\release\client.exe`, satu berkas tanpa installer dan tanpa tanda tangan kode. Workflow yang sama mengemasnya sebagai `Harbor-SSH-windows-x64.zip`. Belum ada uji UI di Windows.
- Arsip server: job `server` dan `server-package` di `.github/workflows/desktop.yml` membangun binary musl statis x86_64 dan aarch64, menjalankan `accounts.py` terhadap keduanya, lalu mengemas `harbor-accounts-ubuntu.tar.gz` beserta `SHA256SUMS`. Unduh artefak `harbor-accounts-ubuntu` dari run tersebut.
- Server native: `cargo build --locked --release -p sync-server`. Untuk cross-build Mac: `bash sync-server/deploy/cross.sh` dengan rustup dan uv. Output `target/<arsitektur>-unknown-linux-musl/release/sync-server`. Script **tidak** membuat arsip deployment. Untuk rilis baru, salin kedua binary sebagai `sync-server-x86_64` dan `sync-server-aarch64` ke folder `harbor-accounts/` dengan `deploy/{install.sh,harbor-accounts.service,terminal.nginx,Caddyfile}`, `tests/accounts.py` dan `README.md` dari crate server. Buat ulang `SHA256SUMS` dari file tersebut sebelum mengarsipkan. Uji pada Ubuntu staging sebelum dipublikasikan.
