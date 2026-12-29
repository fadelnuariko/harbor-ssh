#!/bin/bash
args=()
for arg in "$@"; do case "$arg" in --target=*) ;; *) args+=("$arg");; esac; done
exec "$ZIG" cc -target "$ZTARGET" "${args[@]}"
