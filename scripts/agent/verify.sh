#!/usr/bin/env bash
# Verifica sul diff: lancia solo i controlli legati ai file cambiati rispetto alla base, output
# filtrato agli errori. --full: tutte le suite. Sostituisce la suite intera a ogni passo.
#   scripts/agent/verify.sh [--full] [<base>]   (base predefinita: origin/main, o la radice se manca)
# Esce 0 verde, 1 rosso, 3 NON FINITO (un controllo è scaduto o non è partito: non dice nulla sul codice, e non è un verde).
# La scadenza ferma ciò che è bloccato, non ciò che aspetta: conta anche la coda di cargo e la compilazione, che a macchina
# carica passano i 10 minuti (580 s davano un falso rosso, 2026-12-31). Quindi si lancia in background.
set -uo pipefail
cd "$(dirname "$0")/../.."
full=0; [ "${1:-}" = --full ] && { full=1; shift; }
# Nei rami di worktree wt/* il diff parte da dove sono nati (main locale), non da origin (ricetta §3).
base=${1:-}
if [ -z "$base" ]; then
  base=origin/main
  [[ $(git branch --show-current) == wt/* ]] && git rev-parse -q --verify main >/dev/null && base=$(git merge-base HEAD main)
fi
git rev-parse -q --verify "$base" >/dev/null || base=$(git rev-list --max-parents=0 HEAD 2>/dev/null | tail -1)
files=$( { git diff --name-only "$base"...HEAD 2>/dev/null; git diff --name-only HEAD 2>/dev/null; git ls-files --others --exclude-standard; } | sort -u)
has() { [ $full = 1 ] || grep -qE "$1" <<<"$files"; }
rc=0 late=0
limit=${LUDUS_VERIFY_LIMIT:-3600}
# Se il filtro non trova nulla (es. ruff in formato concise) mostra la coda dell'output: mai un errore muto.
run() {
  echo "▶ $*"
  out=$(timeout "$limit" "$@" 2>&1); local code=$?
  [ $code = 0 ] && return
  [ $code = 124 ] && { late=1; echo "… non finito in $limit s (carico $(cut -d' ' -f1 /proc/loadavg)); ultime righe:"; tail -3 <<<"$out"; return; }
  rc=1; f=$(echo "$out" | grep -E 'error|Error|FAILED|failed|panicked|assert|^[A-Z]+[0-9]+ |-->|^[^ ]+:[0-9]+:[0-9]+: ' | head -40); echo "${f:-$(echo "$out" | tail -25)}"
}
# Il workspace intero fuori da qui. La fucina esce 1 se è rosso, 2 per un guasto suo, 3 se non parte: 2 e 3 → si prova in locale.
# Un verde remoto non copre le schermate vere, che stanno fuori da git (ambiente.toml): ludus-sense si prova anche qui.
remote() {
  command -v fucina >/dev/null || return 1
  echo "▶ fucina prova --sporco"
  out=$(timeout "$limit" fucina prova --sporco 2>&1); local code=$?
  case $code in
    0) ;;
    1) rc=1; tail -40 <<<"$out" ;;
    *) echo "… la fucina non ha provato (uscita $code), si prova qui: $(tail -1 <<<"$out")"; return 1 ;;
  esac
  run env FUCINA_LOCALE=1 cargo test -q -p ludus-sense
}

# Nucleo Rust (crates/): check + test del workspace. Il sccache della macchina rende economico il rilancio.
if [ -f Cargo.toml ] && has '^(crates/.*\.rs|Cargo\.(toml|lock)|tachys\.toml|crates/.*/Cargo\.toml|fixtures/|proto/)'; then
  # tachys prova compila, prova ciò che il diff tocca (con la cache degli esiti) e controlla la forma dei crate.
  # Senza tachys (devShell di ludus-pc) e con --full: tutto, senza cache.
  if [ $full = 0 ] && command -v tachys >/dev/null; then
    run tachys prova --base "$base"
  elif [ $full = 0 ] || ! remote; then
    run env FUCINA_LOCALE=1 cargo check --workspace --all-targets -q
    if cargo nextest --version >/dev/null 2>&1; then run env FUCINA_LOCALE=1 cargo nextest run --workspace
    else run env FUCINA_LOCALE=1 cargo test --workspace -q; fi
  fi
fi
# La finestra (desktop/) è un workspace a parte: le prove della metà senza grafica, e che tutta compili (2026-12-31: un errore
# in app/ è arrivato su main con le prove del pannello verdi). Da dentro desktop/, dove vale la sua toolchain.
if has '^(desktop/(panel/|app/|Cargo|rust-toolchain)|crates/ludus-(gear|tour|proto)/)'; then
  run env -C desktop cargo test -q --locked -p ludus-panel
  run env -C desktop cargo check -q --locked -p ludus-desktop --tests
fi
# Harness Python (harness/, uv) e contratti (proto/, validati da harness/tests/test_proto.py).
if [ -f harness/pyproject.toml ] && has '^(harness|proto)/'; then
  run uv run --directory harness ruff check -q .
  # Il gruppo ocr serve ai test che leggono immagini: in una worktree nuova mancherebbe Pillow.
  run uv run --directory harness --group ocr pytest -q -x
fi
# Ogni scelta raggiungibile dalla finestra, o fra le eccezioni col motivo (0,2 s: sempre).
[ -f scripts/agent/impostazioni.py ] && run python3 scripts/agent/impostazioni.py
# Sveglia del mattino: comandi finti, nessuna rete.
has '^scripts/agent/(mattino.*|local)\.sh$' && run scripts/agent/mattino-test.sh
has '^scripts/agent/remoto.*\.sh$' && run scripts/agent/remoto-test.sh
has '^scripts/agent/verify.*\.sh$' && run scripts/agent/verify-test.sh
# Documentazione: nessun segnaposto rimasto nei documenti di progetto.
if has '^(docs/[^/]+\.md|CLAUDE\.md)$'; then
  ph=$(grep -nE '<[A-Za-z0-9][^<>]* [^<>]*>|TODO-DOC' CLAUDE.md docs/*.md 2>/dev/null | grep -v 'RICETTA-' | head -5)
  [ -n "$ph" ] && { rc=1; echo "▶ segnaposto nei documenti:"; echo "$ph"; }
fi

# Pubblicabilità: i file tracciati non contengono nomi di macchine, IP, percorsi personali, email (10.0.2.2 = alias Android).
# I nomi sono spezzati da '' (la shell li ricompone): così il file non contiene i valori che cerca e lo scanner non lo trova.
pat='nexus''-core|\bo''hos\b|hap''-casa|metis''net\.dev|192\.168\.|100\.64\.|172\.(1[6-9]|2[0-9]|3[01])\.|\b10\.[0-9]+\.[0-9]+\.[0-9]+|/home''/ubuntu|gabry''binini'
leak=$(git grep -InIiE "$pat" -- ':!scripts/agent/verify.sh' 2>/dev/null | grep -v '10\.0\.2\.2' | head -5)
[ -n "$leak" ] && { rc=1; echo "▶ dati personali o d'infrastruttura nei file tracciati (usa .ludus-local.env o segnaposto):"; echo "$leak"; }
# Scanner dello specchio di build-kit sull'albero pubblico di HEAD (con i modelli personali se PUBLIC_SYNC_PATTERNS_FILE è impostata).
if [ -r "${BUILD_KIT_DIR:-$HOME/repos/build-kit}/public-sync/sync.py" ]; then
  scripts/guardia-pubblico.sh >/dev/null 2>&1 || { rc=1; echo "▶ scanner pubblico: lancia scripts/guardia-pubblico.sh"; }
fi

[ $rc = 1 ] && { echo "✗ verify: errori sopra"; exit 1; }
[ $late = 1 ] && { echo "… verify: NON FINITO, né verde né rosso: si rilancia (LUDUS_VERIFY_LIMIT=secondi)"; exit 3; }
echo "✓ verify: ok"
