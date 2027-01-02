#!/usr/bin/env bash
# verify-test.sh — gli esiti di verify.sh (0 verde, 1 rosso, 3 non finito) in un repo finto, con cargo, tachys e fucina finti.
set -u
src=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d) || exit 1
trap 'rm -rf "$tmp"' EXIT
rc=0
fake() { printf '#!/usr/bin/env bash\n%s\n' "$2" >"$tmp/bin/$1" && chmod +x "$tmp/bin/$1"; }

mkdir -p "$tmp/bin" "$tmp/repo/scripts/agent" "$tmp/repo/crates/a" "$tmp/repo/desktop"
cd "$tmp/repo" || exit 1
cp "$src/verify.sh" scripts/agent/
touch Cargo.toml CLAUDE.md
for s in mattino-test remoto-test verify-test; do printf "#!/bin/sh\n" >scripts/agent/$s.sh; chmod +x scripts/agent/$s.sh; done
git init -q . && git add -A && git -c user.name=t -c user.email=t@t commit -qm base
echo '// nuovo' >crates/a/lib.rs
fake cargo 'echo "cargo $*" >>"$CALLS"; exit "${CARGO:-0}"'

# prova <nome> <uscita attesa> <testo atteso> [argomenti di verify.sh]; l'ambiente dice come si comportano i finti
prova() {
  local nome=$1 want=$2 text=$3; shift 3
  : >"$tmp/calls"
  out=$(PATH="$tmp/bin:$PATH" CALLS=$tmp/calls BUILD_KIT_DIR=$tmp LUDUS_VERIFY_LIMIT=2 scripts/agent/verify.sh "$@" HEAD 2>&1); local code=$?
  if [ $code = "$want" ] && grep -qF "$text" <<<"$out"; then echo "ok   $nome"; else rc=1; echo "ROTTO $nome: uscita $code, attesa $want"; echo "$out"; fi
}
chiamato() { grep -qF "$1" "$tmp/calls" || { rc=1; echo "ROTTO: manca la chiamata «$1»"; }; }

fake tachys 'exit 0';                          prova 'verde' 0 'verify: ok'
fake tachys 'echo "test x FAILED"; exit 1';    prova 'test fallito: rosso' 1 'x FAILED'
fake tachys 'sleep 9';                         prova 'scadenza: non finito, non rosso' 3 'NON FINITO'
fake tachys 'exit 0'
fake fucina 'exit 0';                          prova 'intera, fuori' 0 'verify: ok' --full; chiamato 'cargo test -q -p ludus-sense'; chiamato 'cargo check -q --locked -p ludus-desktop'
fake fucina 'echo "test y FAILED"; exit 1';    prova 'intera, rossa fuori' 1 'y FAILED' --full
fake fucina 'exit 3';                          prova 'fucina non partita: si prova qui' 0 'uscita 3' --full; chiamato 'check --workspace'
CARGO=1 prova 'fucina non partita e rosso qui' 1 'errori sopra' --full
fake fucina 'sleep 9';                         CARGO=1 prova 'un rosso vince su un non finito' 1 'errori sopra' --full
exit $rc
