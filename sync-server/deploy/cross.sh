#!/bin/bash
set -eu
# Optional cross build from the workspace root on a Mac with rustup and uv.
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
zig=$(uv run --with ziglang==0.14.1 python -c 'import ziglang,pathlib; print(pathlib.Path(ziglang.__file__).parent/"zig")')
for arch in x86_64 aarch64; do
  triple=$arch-unknown-linux-musl
  rustup target add "$triple"
  chmod +x sync-server/deploy/cc.sh
  env ZIG="$zig" ZTARGET="$arch-linux-musl" "CC_${arch}_unknown_linux_musl=$PWD/sync-server/deploy/cc.sh" "AR_${arch}_unknown_linux_musl=$zig ar" cargo build --locked -j 5 -p sync-server --target "$triple" --release
  file "target/$triple/release/sync-server"
done
