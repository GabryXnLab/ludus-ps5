#!/usr/bin/env bash
# F0.3 misura 5: decode VAAPI di un clip 1080p60 (H.264 e HEVC), con e senza carico CPU.
#   scripts/agent/remoto.sh -- bash bench/vaapi_bench.sh
# Il clip si genera una volta in $TMPDIR (fuori da git). Il carico sono N processi `yes` (N=nproc/2).
set -uo pipefail
d=${LUDUS_BENCH_DIR:-/tmp/ludus-bench}; mkdir -p "$d"
dev=/dev/dri/renderD128
for c in h264 hevc; do
  f=$d/clip-$c.mp4
  [ -f "$f" ] || ffmpeg -v error -y -f lavfi -i testsrc2=size=1920x1080:rate=60 -t 20 \
    -c:v $([ $c = h264 ] && echo libx264 || echo libx265) -preset veryfast -pix_fmt yuv420p \
    $([ $c = hevc ] && echo '-x265-params log-level=error') "$f"
done
echo "carico medio all'avvio: $(cut -d' ' -f1-3 /proc/loadavg)"
echo "| codec | modalità | fps | CPU% ffmpeg (100=1 core) | carico medio |"
echo "|---|---|---|---|---|"
run() { # codec modalità hwargs...
  local c=$1 m=$2; shift 2
  local out; out=$( { /usr/bin/env time -f 'TIME %e %U %S' ffmpeg -v error -benchmark "$@" -i "$d/clip-$c.mp4" -f null - ; } 2>&1 )
  local t; t=$(printf '%s\n' "$out" | awk '/^TIME/{print $2, $3+$4}')
  local frames=1200 w=${t% *} cpu=${t#* }
  echo "| $c | $m | $(awk -v f=$frames -v w=$w 'BEGIN{printf "%.0f", f/w}') | $(awk -v c=$cpu -v w=$w 'BEGIN{printf "%.0f", c/w*100}') | $(cut -d' ' -f1 /proc/loadavg) |"
}
for c in h264 hevc; do
  run $c "VAAPI" -hwaccel vaapi -hwaccel_device $dev -hwaccel_output_format vaapi
  run $c "software" -threads 1
done
n=$(( $(nproc) / 2 )); pids=()
for _ in $(seq $n); do yes >/dev/null & pids+=($!); done
for c in h264 hevc; do
  run $c "VAAPI + $n core carichi" -hwaccel vaapi -hwaccel_device $dev -hwaccel_output_format vaapi
done
kill "${pids[@]}"
