#!/usr/bin/env bash
# DB.9 su ludus-pc: audio di ludusd da PipeWire (monitor dell'uscita) a chiaki-tap (PCM dello stream), con misura
# prima/dopo. Prende il lock della PS5. Prima: rec con LUDUS_AUDIO=pw, tasti alternati e un tono suonato da ludus-pc a
# metà; poi installa il chiaki-tap nuovo (~/ludus-tap-build/result-tap), LUDUS_AUDIO=cmd, riavvia ludusd e chiaki;
# dopo: stessa rec. Infine av_skew su entrambe e `ludus sound scan` del tono (tagliato dalla rec di prima) sulle due:
# dopo deve dare 0 rilevamenti. Se dopo non arriva audio torna indietro da solo (ludusd.env.prima-db9).
#   LUDUS_COLLAUDO=1 bench/db9_collaudo.sh   (su ludus-pc, da ~/ludus-tap-build con av_skew.py e chiaki_tap.sh accanto)
set -uo pipefail
exec 9>~/.cache/ludus-ps5.lock
for i in $(seq 13); do flock -w 300 9 && break; [ "$i" = 13 ] && { echo "PS5 occupata da un'ora"; exit 75; }; echo "aspetto il lock della PS5 $(date +%T)"; done
[ "${LUDUS_COLLAUDO:-}" = 1 ] || { echo "serve LUDUS_COLLAUDO=1"; exit 2; }
L=~/.local/bin/ludus B=~/ludus-tap-build O=~/ludus-db9 C=~/.config/ludus S=~/.local/share/ludus
rm -rf "$O" && mkdir -p "$O"
$L status | grep -q 'proprietario Absent' || { echo "proprietario presente: niente collaudo"; exit 3; }
python3 - "$O/tono.wav" <<'EOF'
import math, struct, sys, wave
w = wave.open(sys.argv[1], "wb"); w.setnchannels(2); w.setsampwidth(2); w.setframerate(48000)
w.writeframes(b"".join(struct.pack("<hh", v, v) for v in (int(8000 * math.sin(2 * math.pi * 1000 * i / 48000)) for i in range(48000))))
EOF
tasti() { case "$($L status)" in *"schermata ps5.home"*) echo RT:120,LT:120 ;; *) echo DN:120,UP:120 ;; esac; }
su() { timeout 150 $L up >/dev/null; for _ in $(seq 40); do $L status | grep -q 'stream Up' && return 0; sleep 3; done; return 1; }

echo "== prima (LUDUS_AUDIO=$(grep -o '^LUDUS_AUDIO=.*' $C/ludusd.env)) $(date +%T)"
su || { echo "stream non su"; exit 1; }
$L status | cut -c1-160
python3 $B/av_skew.py --registra -n 24 --tasti "$(tasti)" --tono "$O/tono.wav" "$O/prima"

echo "== cambio $(date +%T)"
cp $C/ludusd.env $C/ludusd.env.prima-db9
cp $S/chiaki_tap.sh $S/chiaki_tap.sh.prima-db9
# Il link è già radice del GC (gcroots/auto lo segue), basta ripuntarlo.
readlink $S/chiaki-tap > $O/chiaki-tap.prima
ln -sfn "$(readlink -f $B/result-tap)" $S/chiaki-tap
cp $B/chiaki_tap.sh $S/chiaki_tap.sh
sed -i -e '/^LUDUS_AUDIO=/d' -e '/^LUDUS_AUDIO_CMD=/d' $C/ludusd.env
printf 'LUDUS_AUDIO=cmd\nLUDUS_AUDIO_CMD=exec cat /run/user/1000/chiaki-tap.pcm\n' >> $C/ludusd.env
for p in $(pgrep -f 'chiaki-wrapped|/bin/chiaki'); do tr '\0' '\n' <"/proc/$p/environ" 2>/dev/null | grep -q '^CHIAKI_TAP=' && kill -KILL "$p"; done
systemctl --user restart ludusd; sleep 8
su || echo "stream non su dopo il cambio"
sleep 5
$L status | cut -c1-160
tr '\0' '\n' </proc/$(pgrep -f '/bin/chiaki ' | head -1)/environ 2>/dev/null | grep CHIAKI_TAP

echo "== dopo $(date +%T)"
python3 $B/av_skew.py --registra -n 24 --tasti "$(tasti)" --tono "$O/tono.wav" "$O/dopo"
n=$(wc -l < "$O/dopo/audio.jsonl" 2>/dev/null || echo 0)
echo "blocchi audio dopo: $n"
if [ "$n" -lt 100 ]; then
  echo "== niente audio da chiaki-tap: torno indietro"
  cp $C/ludusd.env.prima-db9 $C/ludusd.env; cp $S/chiaki_tap.sh.prima-db9 $S/chiaki_tap.sh
  ln -sfn "$(cat $O/chiaki-tap.prima)" $S/chiaki-tap
  systemctl --user restart ludusd; sleep 8; su; exit 1
fi

echo "== tono $(date +%T)"
t=$(python3 - "$O/prima" <<'EOF'
import json, sys, wave, array, math
d = sys.argv[1]
ins = [json.loads(x) for x in open(f"{d}/inputs.jsonl")]
pr = [r["t_ms"] for i, r in enumerate(ins) if r["buttons"] and (i == 0 or not ins[i - 1]["buttons"])]
gaps = [(b - a, a) for a, b in zip(pr, pr[1:])]
_, a = max(gaps)  # la pausa del tono è la più lunga
w = wave.open(f"{d}/audio.wav"); ch = w.getnchannels()
for c in map(json.loads, open(f"{d}/audio.jsonl")):
    if c["t_ms"] < a + 400:
        continue
    w.setpos(c["offset"] // ch); s = array.array("h", w.readframes(c["len"] // ch))
    if math.sqrt(sum(x * x for x in s) / len(s)) > 1500:
        print(c["t_ms"]); break
EOF
)
echo "tono nella rec di prima a t_ms=$t"
[ -n "$t" ] && $L sound cut "$O/prima" "$t" "$O/tono_db9" --ms 500 && {
  echo "scan prima:"; $L sound scan "$O/tono_db9" "$O/prima"
  echo "scan dopo:"; $L sound scan "$O/tono_db9" "$O/dopo"
}
echo "== fine $(date +%T)"
