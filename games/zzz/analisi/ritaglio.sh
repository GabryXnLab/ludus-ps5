# foglio.sh sessione passo_ms ms1:da:a … → una riga di immagini per istante (jpg su stdout)
cd ~/.local/share/ludus/demos/games/zzz/$1; step=$2; shift 2; st=$(jq .start_ms meta.json); W=$(jq .width meta.json); H=$(jq .height meta.json); O=$(mktemp -d /tmp/fg.XXXX); r=10
head -n -1 frames.jsonl | jq -r '[.t_ms,.file]|@tsv' > $O/f.tsv
for a in "$@"; do IFS=: read m da al <<<"$a"; r=$((r+1)); c=10
 for d in $(seq $da $step $al); do c=$((c+1)); f=$(awk -v t=$((st+m+d)) '$1>=t{print $2;exit}' $O/f.tsv); nice magick -size ${W}x${H} -depth 8 rgb:$f -crop ${C} +repage -resize 300% $O/$r-$c.png; done; done
nice magick montage $O/*.png -tile $((c-10))x -geometry ${G:-380x}+2+2 -quality 80 jpg:-; rm -r $O
