#!/bin/bash
# stringi.sh sessione : frames/*.rgb → frames.mkv senza perdita (x264 qp 0, RGB); toglie i .rgb solo se l'impronta di tutti i byte coincide.
# Per rifarli: ffmpeg -i frames.mkv -f rawvideo -pix_fmt rgb24 - , a pezzi di larghezza×altezza×3, nell'ordine di frames.jsonl
. "$(dirname "$0")/../../../scripts/agent/local.sh"
timeout 110 ssh $LUDUS_REMOTO_HOST 'set -eo pipefail; cd ~/.local/share/ludus/demos/games/zzz/'"$1"'; [ ! -e frames.mkv ]; W=$(jq .width meta.json); H=$(jq .height meta.json); command -v ffmpeg >/dev/null || { echo "manca ffmpeg"; exit 1; }
a=$(find frames -name "*.rgb" | sort | xargs cat | sha256sum); find frames -name "*.rgb" | sort | xargs cat | nice ffmpeg -v error -f rawvideo -pix_fmt rgb24 -s ${W}x$H -r 20 -i - -c:v libx264rgb -qp 0 -preset ultrafast -threads 2 frames.mkv
b=$(nice ffmpeg -v error -i frames.mkv -f rawvideo -pix_fmt rgb24 - | sha256sum); [ "$a" = "$b" ] || { echo "impronta diversa: i .rgb restano"; exit 1; }
p=$(du -sh frames | cut -f1); rm -r frames; echo "$p → $(du -h frames.mkv | cut -f1), identico"; df -h ~ | tail -1'
