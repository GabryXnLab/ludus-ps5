#!/usr/bin/env bash
# remoto.sh — lancia un comando su ludus-pc (x86, dove girano chiaki-ng e la PS5) invece che su dev-server: copia
# i sorgenti del checkout o della worktree corrente e restituisce output ed exit code. Modello: Athena.
#
#   scripts/agent/remoto.sh -- cargo test --workspace                     # dalla radice di un checkout/worktree
#   scripts/agent/remoto.sh --riporta target-out -- cargo …               # riporta un percorso relativo (ripetibile)
#   scripts/agent/remoto.sh --chiudi <nome>                               # toglie la copia remota (worktree chiusa)
#   LUDUS_LOCALE=1 scripts/agent/remoto.sh -- …                          # forza l'esecuzione qui
#
# Perché: dev-server ha 4 core ARM e un disco condiviso con CI e servizi; ludusd e i banchi di misura vanno
# provati sull'x86 di ludus-pc, accanto a chiaki-ng. ludus-pc compila con la sua target (~/.cache/ludus-remoto/target).
# ludus-pc è il PC di casa: se è spento lo sveglia (WoL dal router), e se non risponde o ha poco disco il
# comando gira in locale — ludus-pc non è mai un punto di rottura.
#
# Copia: rsync dei file non ignorati da .gitignore (niente .git, target/, .claude/worktrees), con --delete
# che toglie i file cancellati qui ma non tocca gli ignorati di là. Il .cargo/config.toml (ignorato) si riscrive
# con la target di ludus-pc. Gli output restano su ludus-pc: ciò che serve qui si riporta con --riporta.
# Variabili: LUDUS_REMOTO_HOST, LUDUS_SVEGLIA, LUDUS_REMOTO_MIN_GB, LUDUS_REMOTO_SOLO, LUDUS_LOCALE, LUDUS_REMOTO_MAX_S.
set -uo pipefail

. "$(dirname "$0")/local.sh"
HOST=$LUDUS_REMOTO_HOST
SVEGLIA=$LUDUS_SVEGLIA
# Sotto L3 di igiene/soglie.env (la soglia comune del disco) di là non si compila; LUDUS_REMOTO_MIN_GB la sostituisce per un lancio.
soglie=${IGIENE_SOGLIE:-$HOME/repos/agent-skills/igiene/soglie.env}
[ -r "$soglie" ] && . "$soglie"
MIN_GB=${LUDUS_REMOTO_MIN_GB:-${IGIENE_L3_GB:-}}
SOLO=${LUDUS_REMOTO_SOLO:-0}
LOCALE=${LUDUS_LOCALE:-0}
base='ludus-remoto'
rtarget='.cache/ludus-remoto/target'
ssh_opts=(-o ConnectTimeout=5 -o BatchMode=yes -o ServerAliveInterval=15)

if [ "${1:-}" = --chiudi ]; then
  nome=${2:?uso: remoto.sh --chiudi <nome>}
  ssh "${ssh_opts[@]}" "$HOST" "rm -rf ~/$base/$(printf %q "$nome")" 2>/dev/null || true
  exit 0
fi

riporta=()
while [ $# -gt 0 ]; do
  case "$1" in
    --riporta) riporta+=("${2:?--riporta vuole un percorso}"); shift 2 ;;
    --) shift; break ;;
    *) echo "uso: remoto.sh [--riporta <percorso>]… -- <comando…>" >&2; exit 2 ;;
  esac
done
[ $# -gt 0 ] || { echo "uso: remoto.sh [--riporta <percorso>]… -- <comando…>" >&2; exit 2; }

root=$(git rev-parse --show-toplevel) || exit 2
rel=$(git rev-parse --show-prefix)
# La copia remota si chiama come la worktree, o come il checkout principale (main).
case "$root" in */.claude/worktrees/*) nome=$(basename "$root") ;; *) nome=main ;; esac
cmd=$(printf '%q ' "$@")
qui=$PWD

# LUDUS_REMOTO_SOLO=1: chi poi usa il binario di là non deve installare quello vecchio dopo una build fatta qui.
locale() {
  [ "$SOLO" = 1 ] && { echo "[remoto] $1: serve ludus-pc, non eseguo" >&2; exit 3; }
  echo "[remoto] $1: eseguo qui" >&2; cd "$qui" && exec bash -c "$cmd"
}

[ "$LOCALE" = 1 ] && locale "LUDUS_LOCALE=1"
[ -n "$MIN_GB" ] || locale "soglie del disco non leggibili ($soglie)"
# 01:00-08:00 ludus-pc è spento per scelta del proprietario (presa Shelly dei router, infra-wiki 2026-10-23):
# svegliarlo e aspettare i timeout costa solo tempo.
ora=$(date +%-H); [ "$ora" -ge 1 ] && [ "$ora" -lt 8 ] && locale "$HOST spento di notte (01-08)"
if ! ssh "${ssh_opts[@]}" "$HOST" true 2>/dev/null; then
  echo "[remoto] $HOST non risponde: lo sveglio" >&2
  "$SVEGLIA" wake >/dev/null 2>&1 || locale "$HOST spento o irraggiungibile"
fi

# ludus-pc è NixOS senza rustup: senza un cargo che risponda (l'involucro di build-kit c'è anche da solo) il comando gira nel devShell di flake.nix (toolchain comune di build-kit).
libero=$(ssh "${ssh_opts[@]}" "$HOST" "PATH=\$HOME/.cargo/bin:\$PATH; if cargo --version >/dev/null 2>&1; then echo cargo; elif command -v nix >/dev/null; then echo nix; else echo SENZA_CARGO; fi; echo \$(df --output=avail -BG ~ | tail -1 | tr -dc 0-9) \$HOME") ||
  locale "$HOST non risponde dopo il risveglio"
case "$libero" in SENZA_CARGO*) locale "$HOST non ha cargo né nix" ;; esac
read -r modo libero rhome <<<"$(echo $libero)"
[ "${libero:-0}" -ge "$MIN_GB" ] || locale "$HOST ha ${libero:-?} GB liberi"

dest="$base/$nome"
# I comandi degli agenti portano percorsi assoluti di qui (cd nella worktree, CARGO_TARGET_DIR della target
# condivisa): su ludus-pc diventano quelli della copia e della target remota. Prima la target, che sta sotto $root
# o sotto il checkout principale.
principale=${root%/.claude/worktrees/*}
cmd=${cmd//"$(printf %q "$principale")/target"/$rhome/$rtarget}
cmd=${cmd//"$principale/target"/$rhome/$rtarget}
cmd=${cmd//"$(printf %q "$root")"/$rhome/$dest}
cmd=${cmd//"$root"/$rhome/$dest}
# Un .git vuoto (escluso dal rsync, quindi mai cancellato): gli script del repo trovano la radice con git rev-parse.
ssh "${ssh_opts[@]}" "$HOST" "mkdir -p ~/$dest/.cargo ~/$rtarget && { [ -e ~/$dest/.git ] || git init -q ~/$dest 2>/dev/null || true; }" ||
  locale "mkdir su $HOST fallito"
rsync -az --delete -e "ssh ${ssh_opts[*]}" --exclude=.git --exclude=/.cargo/ --exclude=target/ \
  --exclude=/.claude/worktrees/ --filter=':- .gitignore' "$root/" "$HOST:$dest/" || locale "rsync verso $HOST fallito"
if [ -f "$root/.cargo/config.toml" ]; then
  ssh "${ssh_opts[@]}" "$HOST" "sed 's|^target-dir = .*|target-dir = \"'\$HOME/$rtarget'\"|' > ~/$dest/.cargo/config.toml" \
    < "$root/.cargo/config.toml"
fi

# nice: è il PC del proprietario, una build non deve renderlo inusabile.
esegui="nice -n 10 bash -c $(printf %q "$cmd")"
# Solo i file del flake in una cartella a parte: `path:` sulla copia intera la ricopierebbe nello store a ogni comando.
if [ "$modo" = nix ]; then
  fdir=.cache/ludus-remoto/flake
  ssh "${ssh_opts[@]}" "$HOST" "mkdir -p ~/$fdir" &&
    # flake.lock nasce al primo `nix develop` su ludus-pc (dev-server non ha nix): si copia solo se c'è.
    rsync -az --delete -e "ssh ${ssh_opts[*]}" "$root/flake.nix" "$root/rust-toolchain.toml" \
      $( [ -f "$root/flake.lock" ] && printf %q "$root/flake.lock" ) "$HOST:$fdir/" || locale "copia del flake verso $HOST fallita"
  esegui="nix develop path:\$HOME/$fdir --command $esegui"
fi
# Un solo comando per copia remota (flock -n: un rilancio mentre il primo gira esce subito, senza raddoppiare la
# build; in Athena due verify in parallelo raddoppiavano i tempi) e un tetto di tempo (LUDUS_REMOTO_MAX_S, 1500 s:
# oltre, la target è fredda o c'è un guasto, e l'agente riporta invece di rilanciare).
MAXS=${LUDUS_REMOTO_MAX_S:-1500}
ssh "${ssh_opts[@]}" "$HOST" "mkdir -p ~/.cache/ludus-remoto && cd ~/$dest/$rel && export PATH=\$HOME/.cargo/bin:\$PATH CARGO_TARGET_DIR=\$HOME/$rtarget \
  && flock -n -E 75 ~/.cache/ludus-remoto/$nome.lock timeout $MAXS $esegui"
rc=$?
[ "$rc" = 75 ] && echo "[remoto] un comando di '$nome' è già in corso su $HOST: aspetta che finisca, non rilanciare" >&2
[ "$rc" = 124 ] && echo "[remoto] oltre ${MAXS}s su $HOST: target fredda o guasto; riporta, non rilanciare" >&2

for p in "${riporta[@]}"; do
  mkdir -p "$root/$(dirname "$p")"
  rsync -az -e "ssh ${ssh_opts[*]}" "$HOST:$dest/$p" "$root/$(dirname "$p")/" || { echo "[remoto] non ho potuto riportare $p" >&2; [ "$rc" -eq 0 ] && rc=1; }
done
exit "$rc"
