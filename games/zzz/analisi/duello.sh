#!/bin/bash
# duello.sh [secondi, 60] : le 8+8 battaglie di Ambusher, tasti veri, alternate piano e vive. Si ferma da sé quando lo dice duello.py (danno, o 8+8 valide) e appena il proprietario muove il controller; rilanciato riprende da dove era.
# Prima: console ceduta per iscritto, ombra superata (IMPARA.md, punto 2), allenamento con Ambusher cominciato, stesso personaggio e livello, interruttori spenti, niente compilazioni sul PC.
# I conti si fanno fra una battaglia e l'altra, mai durante: caricano il PC.
. "$(dirname "$0")/../../../scripts/agent/local.sh"; d=$(cd "$(dirname "$0")" && pwd); O=~/.cache/ludus-impara/duello; H=$LUDUS_REMOTO_HOST; s=${1:-60}; T=games/zzz/triggers; mkdir -p "$O"; touch "$O/ordine.txt"
[ "${CONSOLE_CEDUTA:-}" = 1 ] || { echo "CONSOLE_CEDUTA=1 solo dopo il messaggio dell'orchestratrice"; exit 1; }
giudizio() { uv run -q --directory "$d/../../../harness" python "$d/duello.py" "$O"; }
ssh "$H" 'systemctl --user show-environment | grep -qx LUDUS_REC_VIDEO=640x360@20' || { echo "ludusd non registra a 640x360@20: seduta-schivata.sh prepara"; exit 1; }
for f in ambusher_cue ambusher_perfect ambusher_again ambusher_live_cue dodge_chain; do
  ssh "$H" "cat ~/ludus-workspace/$T/$f.json" | cmp -s - "$d/../triggers/$f.json" || { echo "sul PC $f.json manca o è diversa"; exit 1; }
done
ssh "$H" mkdir -p .cache/ludus-impara .cache/ludus-schivata; scp -q "$d/numero.py" "$d/ritagli_frames.py" "$H:.cache/ludus-impara/"; scp -q "$d/segnali.py" "$H:.cache/ludus-schivata/"
while :; do
  if [ -s "$O/ordine.txt" ]; then
    v=$(giudizio); r=$?; echo "$v"; case "$(tail -1 <<<"$v")" in CONTINUA) ;; PASSA|"NON PASSA"|FERMA) exit $r ;; *) echo "duello.py non ha dato un esito"; exit 2 ;; esac
    [ "$(grep -E ' (NON VALE|vale),' <<<"$v" | tail -2 | grep -c 'NON VALE')" -lt 2 ] || { echo 'due battaglie di fila che non valgono: mi fermo'; exit 1; }
    # tocca al braccio che ha meno battaglie valide; a pari, al piano: l'ordine resta alternato anche dopo una da rifare
    a=piano; [ "$(grep -c 'piano.* vale' <<<"$v")" -le "$(grep -c 'vive.* vale' <<<"$v")" ] || a=vive
  else a=piano; fi
  n=duello-$(date +%m%d-%H%M%S)-$a
  if [ $a = piano ]; then R=$T/ambusher_cue,$T/ambusher_perfect,$T/ambusher_again; else R=$T/ambusher_live_cue,$T/dodge_chain; fi
  SOLO=1 REGOLE=$R "$d/battaglia.sh" "$n" "$s" || exit 1
  while sleep 5; do ssh -o ConnectTimeout=10 "$H" 'systemctl --user is-active -q ludus-battaglia'; r=$?; [ $r = 0 ] || [ $r = 255 ] || break; done   # 255 = rete caduta
  # il proprietario vuole giocare: niente conti, che caricano il PC, e niente altra battaglia
  ssh "$H" "grep -q 'controller del proprietario' /tmp/battaglia-$n.log" && { echo "il proprietario ha mosso il controller: mi fermo. Registrazione parziale, se c'è, da comprimere a PC libero con stringi.sh $n"; exit 4; }
  ssh "$H" "[ -s ~/.local/share/ludus/demos/games/zzz/$n/meta.json ]" || { echo "$n: nessuna registrazione, vedere /tmp/battaglia-$n.log"; exit 1; }
  echo "$n $a $s" >> "$O/ordine.txt"
  timeout 300 ssh "$H" "cd ~/.local/share/ludus/demos/games/zzz; export OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1; P='nice uv run -q --no-project --with numpy --with scipy python'
    ~/.local/bin/ludus sound scan ~/ludus-workspace/games/zzz/sounds/attacco_medio $n > ../zzz-analisi/suoni-$n.txt 2>&1; \$P ~/.cache/ludus-schivata/segnali.py $n >/dev/null; \$P ~/.cache/ludus-impara/numero.py ~/.cache/ludus-impara/num $n"
  P=$H:.local/share/ludus/demos/games; scp -q "$P/zzz-analisi/segnali-$n.json" "$P/zzz-analisi/suoni-$n.txt" "$H:.cache/ludus-impara/num/numero-$n.jsonl" "$O/"
  scp -q "$P/zzz/$n/meta.json" "$O/meta-$n.json"; scp -q "$P/zzz/$n/events.jsonl" "$O/eventi-$n.jsonl"
  "$d/stringi.sh" "$n" || echo "$n: non compressa, guardare il disco"
done
