#!/usr/bin/env bash
# uso (su ludus-pc): corsa.sh <etichetta> <obiettivo>   — MAXT/MAXS/MAXC nell'ambiente
# Una corsa dell'agente sulla PS5 vera con tutto ciò che serve a capirla dopo (richiesta del proprietario):
# video (ludus rec, poi mp4), journal di ludusd e log di chiaki in ~/.cache/ludus-agent/<etichetta>-rec/.
cd ~/ludus-remoto/main
# Una PS5 sola per due autopilota (fase 2 e traccia D): il lock tiene l'intera corsa.
mkdir -p ~/.cache; exec 9>~/.cache/ludus-ps5.lock; flock -w 1800 9 || { echo "PS5 occupata da un altro autopilota da 30 min"; exit 75; }
export LUDUS_COLLAUDO=1 SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt
uptime > /tmp/$1.uptime
R=~/.cache/ludus-agent/$1-rec; mkdir -p $R; ~/.local/bin/ludus rec $R/video; T0=$(date +%H:%M:%S)
G="$2"
# Senza nix develop: il venv di harness basta (come per ocr_server) e un GC dello store faceva riscaricare tutto il
# devShell prima di ogni corsa (31/10 23:00: >10 min fermo su «copying path»).
~/.local/bin/uv run -q --directory harness python -m ludus.agent "$G" --workdir ~/.cache/ludus-agent/$1 --ocr --max-turns ${MAXT:-40} --max-s ${MAXS:-400} --max-cost ${MAXC:-0.05} > /tmp/$1.log 2>&1
~/.local/bin/ludus rec-stop
# I frame raw (320x180, 10 fps) fanno ~6 GB/ora e zstd li riduce solo di 1,4x: col disco di ludus-pc pieno restano
# solo come mp4 (frames.jsonl e inputs.jsonl rimangono per i tempi esatti).
F=$R/video/frames
if [ -d $F ] && find $F -name '*.rgb' | sort | xargs cat | ffmpeg -loglevel error -y -f rawvideo -pix_fmt rgb24 \
     -s 320x180 -r 10 -i - -c:v libx264 -crf 23 -pix_fmt yuv420p $R/video.mp4; then rm -r $F; fi
journalctl --user -u ludusd --since $T0 --no-pager | grep -v -E "\[ocr\]|RapidOCR" > $R/ludusd.journal
cp $(ls -t ~/.var/app/io.github.streetpea.Chiaki4deck/data/Chiaki/Chiaki/log/*.log | head -3) $R/
echo fine >> /tmp/$1.log
