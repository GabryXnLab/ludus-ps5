#!/usr/bin/env bash
# app-gradle.sh — Gradle di app/ per gli agenti: ambiente SDK/NDK/JDK pronto, daemon caldo, una ABI,
# AAPT2 via Box64 su aarch64, output filtrato (errori, test falliti, esito).
#
# Uso (dalla radice del checkout):
#   scripts/agent/app-gradle.sh :app:compileReleaseKotlin
#   scripts/agent/app-gradle.sh :app:testDebugUnitTest
#   LUDUS_ABIS=arm64-v8a,x86_64 scripts/agent/app-gradle.sh :app:assembleRelease
#   LUDUS_FULL=1 …   output intero (diagnosi)
#   LUDUS_JNI=1 …    compila comunque la .so anche per i soli compile*Kotlin
#   LUDUS_BINDINGS_DIR=<dir> …   binding Kotlin da un'altra cartella (prove)
#
# I soli compile*Kotlin non hanno bisogno della .so (i binding Kotlin sono sorgenti versionati): buildProtoJni si salta.
set -uo pipefail

ROOT="$(git rev-parse --show-toplevel)"
export ANDROID_HOME="${ANDROID_HOME:-/opt/android-sdk}"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-/opt/android-sdk/ndk/27.3.13750724}"
export JAVA_HOME="${JAVA_HOME:-/usr/lib/jvm/java-17-openjdk-arm64}"
[ -f "$ROOT/app/local.properties" ] || echo "sdk.dir=$ANDROID_HOME" > "$ROOT/app/local.properties"

log="$(mktemp)"
trap 'rm -f "$log"' EXIT

skip=()
if [ -z "${LUDUS_JNI:-}" ] && [ "$#" -gt 0 ]; then
  only_compile=1
  for t in "$@"; do case "$t" in :*:compile*Kotlin) ;; *) only_compile=0 ;; esac; done
  [ "$only_compile" = 1 ] && skip=(-x :proto-bindings:buildProtoJni) \
    && echo "[app-gradle] solo compile Kotlin: .so saltata (LUDUS_JNI=1 per compilarla)"
fi

# AAPT2 di Maven è solo x86-64: su aarch64 si usa quello di build-tools tramite Box64 (come in Riftgate).
aapt2=()
box="$HOME/ci/tools/bin/x86-64-box64"
bt="$(ls -d "$ANDROID_HOME"/build-tools/* 2>/dev/null | sort -V | tail -1)"
if [ "$(uname -m)" = aarch64 ] && [ -x "$box" ] && [ -x "$bt/aapt2" ]; then
  w="${XDG_CACHE_HOME:-$HOME/.cache}/ludus-aapt2-box64/aapt2"
  mkdir -p "${w%/*}"
  printf '#!/bin/sh\nexec %q %q "$@"\n' "$box" "$bt/aapt2" >"$w.tmp" && chmod +x "$w.tmp" && mv "$w.tmp" "$w"
  aapt2=(-Pandroid.aapt2FromMavenOverride="$w")
fi

extra=()
[ -n "${LUDUS_BINDINGS_DIR:-}" ] && extra=(-Pludus.bindingsDir="$LUDUS_BINDINGS_DIR")

workers=$(( $(nproc) / 2 )); [ "$workers" -lt 2 ] && workers=2
start=$(date +%s)
(cd "$ROOT/app" && ./gradlew --daemon -Dorg.gradle.daemon.idletimeout=900000 --max-workers="$workers" \
  "${aapt2[@]}" "${extra[@]}" -Pludus.abis="${LUDUS_ABIS:-arm64-v8a}" \
  --console=plain "${skip[@]}" "$@") >"$log" 2>&1
status=$?
if [ -n "${LUDUS_FULL:-}" ]; then
  cat "$log"
else
  grep -E '^e: |^w: .*(deprecated|unused)|error(\[E[0-9]+\])?:|FAILED|Test.*>.*FAILED|^\s+(java|kotlin|org\.junit)\.[A-Za-z.]*(Error|Exception)|tests completed|BUILD (SUCCESSFUL|FAILED)|What went wrong|panicked|No space left|Killed|could not compile|linker|ld(\.lld)?: |ndk' -A2 "$log" \
    | grep -v '^--$' | head -120
  if [ "$status" -ne 0 ]; then echo "--- coda del log intero (LUDUS_FULL=1 per tutto) ---"; tail -40 "$log"; fi
fi
echo "[app-gradle] $(( $(date +%s) - start )) s, uscita $status"
exit $status
