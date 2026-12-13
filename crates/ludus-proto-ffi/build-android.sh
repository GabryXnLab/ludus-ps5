#!/usr/bin/env bash
# build-android.sh — compila `ludus-proto-ffi` come `libludus_proto_ffi.so` per Android, rigenera i
# binding Kotlin (versionati in bindings/kotlin/) e verifica la libreria. Adattato da Riftgate.
#
# Uso: crates/ludus-proto-ffi/build-android.sh [abi…]     (default: arm64-v8a x86_64; x86_64 = emulatore)
# Env: NDK_HOME (o ANDROID_NDK_HOME/ROOT, o l'ultimo di $ANDROID_SDK_ROOT/ndk), API_LEVEL (24),
#      JNI_DIR (default target/android/jniLibs del repo; relativo = dal repo),
#      BINDINGS_ONLY=1 (solo binding, niente .so Android).
set -euo pipefail

CRATE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(cd "$CRATE_DIR/../.." && pwd)"
API_LEVEL="${API_LEVEL:-24}"
JNI_DIR="${JNI_DIR:-$REPO/target/android/jniLibs}"
case "$JNI_DIR" in /*) ;; *) JNI_DIR="$REPO/$JNI_DIR" ;; esac
LIB_NAME="libludus_proto_ffi.so"
BINDINGS_DIR="$CRATE_DIR/bindings/kotlin"
declare -A RUST_TARGET=([arm64-v8a]=aarch64-linux-android [x86_64]=x86_64-linux-android)
# Le sole librerie che una `.so` dell'app può chiedere al linker di Android.
ALLOWED_NEEDED='^(libc|libm|libdl|liblog)\.so$'
ABIS=("$@"); [ ${#ABIS[@]} -eq 0 ] && ABIS=(arm64-v8a x86_64)

log() { printf '\033[1;36m[proto-ffi]\033[0m %s\n' "$*"; }
die() { printf '\033[1;31m[proto-ffi]\033[0m %s\n' "$*" >&2; exit 1; }

cd "$CRATE_DIR"
TARGET_DIR="${CARGO_TARGET_DIR:-$(cargo metadata --format-version 1 --no-deps \
  | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')}"

# ── Binding Kotlin, dalla libreria dell'host ────────────────────────────────
# `touch` + copia subito: la `.so` dell'host ha nome senza hash ed è condivisa fra worktree (misura Riftgate, 2026-10-08).
# Prima in una cartella nuova, poi al posto dei vecchi: un bindgen fallito non lascia il repo senza binding.
log "Binding Kotlin → ${BINDINGS_DIR#"$REPO"/}"
touch "$CRATE_DIR/src/lib.rs"
cargo build --lib --quiet
host_dir="$(mktemp -d)"; fresh="$(mktemp -d)"
cp "$TARGET_DIR/debug/$LIB_NAME" "$host_dir/$LIB_NAME"
cargo run --quiet --features cli --bin uniffi-bindgen -- \
  generate --no-format --language kotlin --out-dir "$fresh" "$host_dir/$LIB_NAME"
rm -rf "$host_dir" "$BINDINGS_DIR"
mkdir -p "$(dirname "$BINDINGS_DIR")"
mv "$fresh" "$BINDINGS_DIR"
[ -n "${BINDINGS_ONLY:-}" ] && { log "Fatto (solo binding)."; exit 0; }

# ── NDK ─────────────────────────────────────────────────────────────────────
NDK=""
for c in "${NDK_HOME:-}" "${ANDROID_NDK_HOME:-}" "${ANDROID_NDK_ROOT:-}"; do
  [ -n "$c" ] && [ -d "$c" ] && { NDK="$c"; break; }
done
if [ -z "$NDK" ]; then
  sdk="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-/opt/android-sdk}}"
  # Su aarch64 conta l'ultimo NDK che ha anche `prebuilt/linux-aarch64` (27.x su dev-server; 28.x no).
  NDK="$(ls -d "$sdk"/ndk/*/toolchains/llvm/prebuilt/linux-"$(uname -m)" 2>/dev/null | sed 's|/toolchains/.*||' | sort -V | tail -1 || true)"
  [ -n "$NDK" ] || NDK="$(ls -d "$sdk"/ndk/* 2>/dev/null | sort -V | tail -1 || true)"
fi
[ -d "$NDK" ] || die "NDK non trovato: esporta NDK_HOME."

# cargo-ndk 4 cerca il clang solo in `prebuilt/linux-x86_64`, che su un host aarch64 (dev-server) non parte.
# Si usa un NDK sovrapposto fuori dal repo: link all'originale tranne `linux-x86_64`, che prende `bin/` da
# `linux-aarch64` (clang e clang++ con il sysroot esplicito) e il resto da `linux-x86_64`.
ndk_aarch64_overlay() {
  local pre="$1/toolchains/llvm/prebuilt" ov="${XDG_CACHE_HOME:-$HOME/.cache}/ludus-ndk-aarch64/$(basename "$1")"
  local x="$ov/toolchains/llvm/prebuilt/linux-x86_64"
  if [ ! -e "$x/bin" ]; then
    rm -rf "$ov"; mkdir -p "$x"
    for e in "$1"/*; do [ "$(basename "$e")" = toolchains ] || ln -s "$e" "$ov/"; done
    for e in "$1"/toolchains/*; do [ "$(basename "$e")" = llvm ] || ln -s "$e" "$ov/toolchains/"; done
    for e in "$1"/toolchains/llvm/*; do [ "$(basename "$e")" = prebuilt ] || ln -s "$e" "$ov/toolchains/llvm/"; done
    for e in "$pre"/linux-x86_64/*; do [ "$(basename "$e")" = bin ] || ln -s "$e" "$x/"; done
    mkdir "$x/bin.tmp"
    for e in "$pre"/linux-aarch64/bin/*; do ln -s "$e" "$x/bin.tmp/"; done
    for c in clang clang++; do
      rm "$x/bin.tmp/$c"
      printf '#!/usr/bin/env bash\ncase " $* " in *" --target="*android*) exec %q --sysroot=%q "$@" ;; esac\nexec %q "$@"\n' \
        "$pre/linux-aarch64/bin/$c" "$pre/linux-x86_64/sysroot" "$pre/linux-aarch64/bin/$c" >"$x/bin.tmp/$c"
      chmod +x "$x/bin.tmp/$c"
    done
    mv "$x/bin.tmp" "$x/bin"
  fi
  echo "$ov"
}
if [ "$(uname -m)" = aarch64 ] && "$NDK/toolchains/llvm/prebuilt/linux-aarch64/bin/clang" --version >/dev/null 2>&1; then
  NDK="$(ndk_aarch64_overlay "$NDK")"
fi
log "NDK: $NDK"

if ! cargo ndk --version >/dev/null 2>&1; then
  ndk_bin="$HOME/ci/tools/cargo-ndk/4.1.2/bin"
  [ -x "$ndk_bin/cargo-ndk" ] && export PATH="$ndk_bin:$PATH"
  cargo ndk --version >/dev/null 2>&1 || die "cargo-ndk assente: cargo install cargo-ndk --locked --version '^4'"
fi
NDK_ARGS=()
for abi in "${ABIS[@]}"; do
  [ -n "${RUST_TARGET[$abi]:-}" ] || die "ABI sconosciuta: $abi"
  # Su ludus-pc (NixOS) non c'è rustup: i target arrivano da rust-toolchain.toml via flake.
  command -v rustup >/dev/null 2>&1 && rustup target add "${RUST_TARGET[$abi]}" >/dev/null
  NDK_ARGS+=(-t "$abi")
done

# ── Librerie Android ────────────────────────────────────────────────────────
log "Compilo per: ${ABIS[*]} (API $API_LEVEL, release) → ${JNI_DIR#"$REPO"/}"
mkdir -p "$JNI_DIR"
touch "$CRATE_DIR/src/lib.rs"
ANDROID_NDK_HOME="$NDK" ANDROID_NDK_ROOT="$NDK" \
  cargo ndk "${NDK_ARGS[@]}" --platform "$API_LEVEL" -o "$JNI_DIR" build --release --lib

# ── Verifica ────────────────────────────────────────────────────────────────
NDK_BIN="$NDK/toolchains/llvm/prebuilt/linux-$(uname -m)/bin"
[ -x "$NDK_BIN/llvm-readelf" ] || NDK_BIN="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
tool() { if [ -x "$NDK_BIN/llvm-$1" ]; then echo "$NDK_BIN/llvm-$1"; else command -v "$1" || die "$1 assente"; fi; }
READELF="$(tool readelf)"; NM="$(tool nm)"
for abi in "${ABIS[@]}"; do
  so="$JNI_DIR/$abi/$LIB_NAME"
  [ -f "$so" ] || die "manca $so"
  needed="$("$READELF" -d "$so" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p')"
  bad="$(grep -Ev "$ALLOWED_NEEDED" <<<"$needed" || true)"
  [ -z "$bad" ] || die "$abi: dipendenze non disponibili su Android: $bad"
  # Tabella letta una volta: `nm | grep -q` con pipefail fallisce a caso (SIGPIPE).
  symbols="$("$NM" -D --defined-only "$so")"
  grep -qw ffi_ludus_proto_ffi_uniffi_contract_version <<<"$symbols" \
    || die "$abi: manca il simbolo ffi_ludus_proto_ffi_uniffi_contract_version"
  log "$abi: $(stat -c %s "$so") byte · NEEDED: $(tr '\n' ' ' <<<"$needed")"
done
log "Fatto."
