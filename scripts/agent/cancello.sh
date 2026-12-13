#!/usr/bin/env bash
# uso (su ludus-pc): cancello.sh <etichetta> [file dei compiti] [opzioni di ludus.trial] — corsa del cancello 2
# (predefinito harness/tasks/cancello2.json) a compiti isolati (scelta del 2026-11-02 sera) con registrazione:
# ISOLA=0: compiti in serie sullo stesso workspace (corse di apprendimento, F2.12).
# video, journal di ludusd e trial.log in ~/.cache/ludus-agent/<etichetta>-rec/, report in ~/.cache/ludus-trial/<etichetta>/.
cd ~/ludus-remoto/main
# Una PS5 sola per due autopilota (fase 2 e traccia D): il lock tiene l'intera corsa.
mkdir -p ~/.cache; exec 9>~/.cache/ludus-ps5.lock; flock -w 1800 9 || { echo "PS5 occupata da un altro autopilota da 30 min"; exit 75; }
export LUDUS_COLLAUDO=1 SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt
L=$1; R=~/.cache/ludus-agent/$L-rec; O=~/.cache/ludus-trial/$L; mkdir -p $R
uptime > $R/uptime; ~/.local/bin/ludus rec $R/video; T0=$(date +%H:%M:%S)
~/.local/bin/uv run -q --directory harness python -m ludus.trial ${2:-tasks/cancello2.json} --label $L --out $O $([ "${ISOLA:-1}" = 0 ] || echo --isola-compiti) "${@:3}" > $R/trial.log 2>&1
echo "uscita $?" >> $R/trial.log
~/.local/bin/ludus rec-stop
F=$R/video/frames
if [ -d $F ] && find $F -name '*.rgb' | sort | xargs cat | ffmpeg -loglevel error -y -f rawvideo -pix_fmt rgb24 \
     -s 320x180 -r 10 -i - -c:v libx264 -crf 23 -pix_fmt yuv420p $R/video.mp4; then rm -r $F; fi
journalctl --user -u ludusd --since $T0 --no-pager | grep -v -E "\[ocr\]|RapidOCR" > $R/ludusd.journal
uptime >> $R/uptime
