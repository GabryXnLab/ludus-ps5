#!/bin/bash
# Parte sul PC di battaglia.sh: nome secondi regole [--shadow]. Con SOLO=1 il proprietario non gioca: se muove il controller ci si ferma.
export LUDUS_COLLAUDO=1; L=~/.local/bin/ludus; D=~/.local/share/ludus/demos/games/zzz/$1; exec > /tmp/battaglia-$1.log 2>&1
libero() { [ "$(df --output=avail -BM ~ | tail -1 | tr -dc 0-9)" -ge 4096 ]; }
[ ! -e "$D" ] || { echo "esiste già"; exit 1; }; libero || { echo "meno di 4 GB"; exit 1; }
fermo() { [ "${SOLO:-}" != 1 ] || $L status --json | grep -q '"owner":"absent"' || { echo "controller del proprietario: mi fermo"; return 1; }; }
fermo || exit 1
cd ~/ludus-workspace || exit 1
$L assist on --rules "$3" ${4:-} --ttl $(($2+15)) || exit 1
trap '$L assist off; $L rec-stop; date' EXIT
$L rec "$D" || exit 1; date
p=$(systemctl --user show -p MainPID --value ludusd)
for i in $(seq "$2"); do sleep 1; fermo || break
  # costo: ogni 10 s immagini ricevute e centesimi di CPU di ludusd, da sottrarre
  [ $((i % 10)) != 0 ] || echo "costo $i $($L status --json | grep -o '"frames":[0-9]*') cpu $(awk '{print $14+$15}' /proc/"$p"/stat)"
  libero || { echo "sotto 4 GB: mi fermo"; break; }
  $L status --json | grep -q '"mode":"assist"' || { echo "assistenza spenta"; break; }
done
