#!/usr/bin/env bash
# mattino-test.sh — prova di mattino.sh senza rete né macchine: finti LUDUS_SVEGLIA, ssh, tmux e sleep nel PATH,
# su una copia degli script in una HOME temporanea (così un .ludus-local.env vero non entra).
#   scripts/agent/mattino-test.sh
# shellcheck disable=SC2016  # il corpo dei finti va scritto letterale
set -u
src=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d) || exit 1
trap 'rm -rf "$tmp"' EXIT
rc=0

fake() { printf '#!/usr/bin/env bash\n%s\n' "$2" >"$tmp/bin/$1" && chmod +x "$tmp/bin/$1"; }

# caso <nome>: HOME nuova con un checkout finto (una fase in corso) e i finti; registro delle chiamate in $tmp/calls.
caso() {
  nome=$1
  rm -rf "${tmp:?}/home" "${tmp:?}/bin"
  mkdir -p "$tmp/home/repos/ludus/scripts/agent" "$tmp/home/repos/ludus/handoff/fase-1" "$tmp/bin"
  cp "$src/mattino.sh" "$src/local.sh" "$tmp/home/repos/ludus/scripts/agent/"
  : >"$tmp/calls"
  : >"$tmp/waits"
  fake sveglia 'echo "sveglia $*" >>"$CALLS"'
  # ssh: «true» = il PC risponde (PC_UP), is-active = ludusd attivo (LUDUSD_UP).
  fake ssh 'echo "ssh ${!#}" >>"$CALLS"
case "${!#}" in true) exit "${PC_UP:-0}" ;; *) exit "${LUDUSD_UP:-0}" ;; esac'
  fake tmux 'echo "tmux $*" >>"$CALLS"
case " $* " in *" has-session "*) exit 1 ;; esac'
  # sleep e timeout segnano in $tmp/waits i secondi che possono durare; sleep non aspetta, timeout esegue e basta.
  fake sleep 'echo "sleep $1" >>"$WAITS"'
  fake timeout 'k=0
[ "$1" = -k ] && { k=$2; shift 2; }
d=$1; shift
echo "timeout $((d + k))" >>"$WAITS"
exec "$@"'
}

lancia() {
  out=$(env HOME="$tmp/home" PATH="$tmp/bin:$PATH" CALLS="$tmp/calls" WAITS="$tmp/waits" LUDUS_SVEGLIA="$tmp/bin/sveglia" \
    LUDUS_REMOTO_HOST=pc-finto "$@" bash "$tmp/home/repos/ludus/scripts/agent/mattino.sh" 2>&1)
  esito=$?
}

conta() { grep -c -- "$1" "$tmp/calls"; }
attendi() { # <descrizione> <ottenuto> <atteso>
  [ "$2" = "$3" ] && return 0
  echo "✗ $nome: $1 = «$2», atteso «$3»"
  echo "$out" | tail -5
  rc=1
}
contiene() { case "$out" in *"$1"*) return 0 ;; esac; echo "✗ $nome: manca «$1» in:"; echo "$out" | tail -5; rc=1; }

caso rifiuto
fake sveglia 'echo "sveglia $*" >>"$CALLS"
echo "troppo presto" >&2
echo "sveglia prevista alle 09:30 (ora minima da spento)" >&2
exit 1'
lancia
attendi "uscita" "$esito" 0
attendi "chiamate alla sveglia" "$(conta '^sveglia wake$')" 1
attendi "chiamate totali" "$(wc -l <"$tmp/calls" | tr -d ' ')" 1
attendi "righe di log" "$(printf '%s\n' "$out" | wc -l | tr -d ' ')" 1
contiene "troppo presto"
contiene "sveglia prevista alle 09:30"

# Comando di sveglia mancante: è un rifiuto come gli altri.
caso mancante
lancia LUDUS_SVEGLIA="$tmp/bin/non-esiste"
attendi "uscita" "$esito" 0
attendi "chiamate totali" "$(wc -l <"$tmp/calls" | tr -d ' ')" 0
contiene "non-esiste"

caso sveglia
lancia
attendi "uscita" "$esito" 0
attendi "chiamate alla sveglia" "$(conta '^sveglia wake$')" 1
attendi "rilanci" "$(conta '^tmux .* new -d -s autopilota-ludus .*handoff/fase-1')" 1
contiene "ludusd attivo"
contiene "autopilota rilanciato su handoff/fase-1"

# PC che risponde ma senza ludusd: non è un motivo per risvegliarlo; si prosegue come prima.
caso senza-ludusd
lancia LUDUSD_UP=1
attendi "chiamate alla sveglia" "$(conta '^sveglia wake$')" 1
attendi "rilanci" "$(conta '^tmux .* new ')" 1
contiene "ludusd non attivo"

caso muto
lancia PC_UP=255 LUDUSD_UP=255
attendi "uscita" "$esito" 0
attendi "chiamate alla sveglia" "$(conta '^sveglia wake$')" 3
attendi "rilanci" "$(conta '^tmux .* new ')" 1
contiene "tentativo 3/3"
# ludus-mattino.service ha TimeoutStartSec=45min: nel caso peggiore il rilancio deve arrivare entro 40 minuti.
secondi=$(awk '{s += $2} END {print s + 0}' "$tmp/waits")
[ "$secondi" -le 2400 ] || { echo "✗ $nome: attese nel caso peggiore = $secondi s, limite 2400 s"; rc=1; }
# Anche la durata della sveglia è limitata (300 s più 10 di kill), quindi è nella somma.
attendi "sveglie con limite di tempo" "$(grep -c '^timeout 310$' "$tmp/waits")" 3

# Muto e poi rifiutato al secondo giro: ci si ferma lì, senza rilancio.
caso muto-poi-rifiuto
fake sveglia 'echo "sveglia $*" >>"$CALLS"
[ "$(grep -c "^sveglia" "$CALLS")" = 1 ] && exit 0
echo "nessun lavoro" >&2
exit 1'
lancia PC_UP=255 LUDUSD_UP=255
attendi "uscita" "$esito" 0
attendi "chiamate alla sveglia" "$(conta '^sveglia wake$')" 2
attendi "chiamate a tmux" "$(conta '^tmux')" 0

[ $rc = 0 ] && echo "✓ mattino-test: ok" || echo "✗ mattino-test: errori sopra"
exit $rc
