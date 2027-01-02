#!/usr/bin/env bash
# remoto-test.sh — remoto.sh verso un «PC» finto: ssh esegue qui con un'altra HOME, rsync è quello vero, niente rete né cargo vero.
# Prova che ogni worktree compili nella sua target, e che la pulizia tolga solo ciò che può.
# shellcheck disable=SC2016  # il corpo dei finti va scritto letterale
set -u
src=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d) || exit 1
trap 'rm -rf "$tmp"' EXIT
rc=0
ok() { if eval "$2"; then echo "ok   $1"; else rc=1; echo "ROTTO $1"; echo "$out"; fi; }
fake() { printf '#!/usr/bin/env bash\n%s\n' "$2" >"$tmp/bin/$1" && chmod +x "$tmp/bin/$1"; }

pc=$tmp/pc; C=$pc/.cache/ludus-remoto
mkdir -p "$tmp/bin" "$pc" "$tmp/repo/scripts/agent" "$tmp/fine"
export PC=$pc PATH=$tmp/bin:$PATH LUDUS_REMOTO_HOST=pc LUDUS_SVEGLIA=false LUDUS_REMOTO_SOLO=1 IGIENE_SOGLIE=$tmp/soglie
echo 'IGIENE_L3_GB=15' >"$tmp/soglie"
fake ssh 'while [ $# -gt 0 ]; do case "$1" in -o|-l) shift 2 ;; -*) shift ;; *) break ;; esac; done; shift; cd "$PC" && HOME=$PC exec bash -c "$*"'
fake cargo 'echo "cargo finto"'
fake df 'echo Avail; echo "${LIBERI:-30}G"'
fake date 'case "$*" in +%-H) echo 12 ;; *) exec /usr/bin/env -i /bin/date "$@" ;; esac'
cp "$src/remoto.sh" "$src/local.sh" "$tmp/repo/scripts/agent/"
cd "$tmp/repo" || exit 1
printf '.claude/\n' >.gitignore
git init -q . && git add -A && git -c user.name=t -c user.email=t@t commit -qm base
for w in a b c; do git worktree add -q ".claude/worktrees/$w" -b "$w"; done

# di <copia> <comando…>: remoto.sh da quella worktree
di() { local w=$1; shift; case $w in main) cd "$tmp/repo" ;; *) cd "$tmp/repo/.claude/worktrees/$w" ;; esac && out=$(scripts/agent/remoto.sh "$@" 2>&1); }
T='printf %s "$CARGO_TARGET_DIR"'

di main -- bash -c "$T"; ok 'il checkout principale ha la sua target' '[[ $out == *"/target-main" ]]'
di a -- bash -c "$T; touch \$CARGO_TARGET_DIR/mio"; ok 'una worktree ha la sua target' '[[ $out == *"/target-a" ]]'
di b -- bash -c "$T; ls -A \$CARGO_TARGET_DIR"; ok 'e non vede quella di un'"'"'altra' '[[ $out == *"/target-b"* && $out != *mio* ]]'
di a --target; ok '--target dice dove' '[ "$out" = .cache/ludus-remoto/target-a ]'

mkdir "$C/target-estranea"
touch -d '-3 hours' "$C/target-a/.copia"; touch -d '-2 hours' "$C/target-b/.copia"
di c -- true; ok 'sotto il tetto non si toglie niente' '[ -d "$C/target-a" ] && [ -d "$C/target-b" ]'

LUDUS_REMOTO_TETTO_GB=0 di c -- true
ok 'oltre il tetto si tolgono le altre' '[ ! -e "$C/target-a" ] && [ ! -e "$C/target-b" ]'
ok 'non la propria, né una non fatta da qui' '[ -d "$C/target-c" ] && [ -d "$C/target-estranea" ]'

di a -- true; touch -d '-3 hours' "$C/target-a/.copia"
(flock 9; touch "$tmp/presa"; until [ -e "$tmp/fine/ora" ]; do sleep 0.1; done) 9>"$C/a.lock" &
until [ -e "$tmp/presa" ]; do sleep 0.1; done
LIBERI=10 di c -- true
ok 'una target in uso resta, e a disco scarso non si compila' '[ -d "$C/target-a" ] && [[ $out == *"10 GB liberi"* ]]'
touch "$tmp/fine/ora"; wait
LIBERI=17 di c -- true; ok 'servono 3 GB oltre quelli che devono restare' '[ ! -e "$C/target-a" ] && [[ $out == *"17 GB liberi"* ]]'

di b -- true; di main --chiudi b; ok '--chiudi toglie copia e target' '[ ! -e "$C/target-b" ] && [ ! -e "$pc/ludus-remoto/b" ]'
exit $rc
