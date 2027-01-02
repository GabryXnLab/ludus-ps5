#!/bin/bash
# Parte sul PC di misura-ascolto.sh: secondi di ogni blocco. Assistenza in ombra, nessun tasto. Ordine senza-con-con-senza: una deriva lenta pesa uguale sui due bracci.
# La raccolta si accende con LUDUS_CLIPS, non toccando ~/.config/ludus/clips.json: se cade tutto, al riavvio dopo ludusd è quello di prima.
export LUDUS_COLLAUDO=1; L=~/.local/bin/ludus; M=~/.cache/ludus-impara/misura; W=~/ludus-workspace/games/zzz; T=games/zzz/triggers; s=$1
rm -rf "$M"; mkdir -p "$M"; exec > "$M/misura.log" 2>&1
muori() { echo "errore $*"; exit 1; }
exec 9>~/.cache/ludus-ps5.lock; flock -n 9 || muori "PS5 occupata"
systemctl --user show-environment | grep -q '^LUDUS_CLIPS=' && muori "LUDUS_CLIPS già impostata da altri"
for f in triggers/hear_{cue,perfect,cross}.json triggers/{ambusher_live_cue,cross_seen}.json damage_number.json; do [ -s "$W/$f" ] || muori "nel workspace manca $f"; done
[ "$(df --output=avail -BM ~ | tail -1 | tr -dc 0-9)" -ge 7000 ] || muori "meno di 7 GB liberi: la raccolta non scriverebbe"
$L status --json | jq -e '.stream=="up"' >/dev/null || muori "stream non su"
faccia=; [ ! -s "$W/boss_face.json" ] || faccia=',"face":"games/zzz/boss_face.json"'
cat > "$M/con.json" <<J
{"dir":"$M/ritagli","buttons":["R1"],"rules":["zzz_hear_perfect"],"keep_free_bytes":5000000000,
 "listen":{"rules":["$T/hear_cue","$T/hear_perfect","$T/hear_cross"],"number":"games/zzz/damage_number.json"$faccia}}
J
fermo() { $L status --json | grep -q '"owner":"absent"' || muori "il proprietario ha mosso il controller: mi fermo"; }
aspetta() { for _ in $(seq "$1"); do sleep 1; fermo; done; }   # un controllo al secondo, uguale nei due bracci
riavvia() {
  systemctl --user restart ludusd || return 1
  for _ in $(seq 30); do $L status >/dev/null 2>&1 && break; sleep 1; done
  timeout 150 $L up >/dev/null
  for _ in $(seq 120); do $L status --json | jq -e '.stream=="up"' >/dev/null && return 0; sleep 0.5; done; return 1
}
fine() { [ -z "$ev" ] || kill "$ev" 2>/dev/null; $L assist off; systemctl --user unset-environment LUDUS_CLIPS; riavvia && echo ripristinato || echo "errore ludusd non è tornato su: guardarlo a mano"; rm -rf "$M/ritagli"; }
ev=; trap fine EXIT
campione() { echo "campione $(date +%s%N) frames $($L status --json | jq .frames) cpu $(awk '{print $14+$15}' /proc/"$p"/stat) rss $(awk '/^VmRSS/{print $2}' /proc/"$p"/status) pc $(awk 'NR==1{print $2+$3+$4+$7+$8}' /proc/stat)"; }
fermo; i=0
for a in senza con con senza; do i=$((i+1)); rm -rf "$M/ritagli"; fermo
  systemctl --user set-environment LUDUS_CLIPS="$M/$a.json"; riavvia || muori "stream non tornato al blocco $i"   # senza.json non esiste: raccolta spenta
  p=$(systemctl --user show -p MainPID --value ludusd); aspetta 15; $L snap "$M/blocco-$i.png"   # dopo il riavvio il gioco può mostrare un menu
  $L events > "$M/eventi-$i.jsonl" & ev=$!
  $L assist on --rules "$T/ambusher_live_cue,$T/cross_seen" --shadow --ttl $((s+15)) || muori "assistenza rifiutata"
  echo "blocco $i $a"; campione
  for k in $(seq $((s/10))); do aspetta 10; campione
    [ "$k" != 4 ] || grep -q zzz_ambusher_live_cue "$M/eventi-$i.jsonl" || muori "blocco $i: nessun segnale d'attacco in 40 s, guardare blocco-$i.png (menu o pausa?)"
  done
  $L assist off; kill "$ev"; ev=
  echo "raccolti $(find "$M/ritagli" -name '*.clip' 2>/dev/null | wc -l) diari $(find "$M/ritagli" -name '*.facts*' 2>/dev/null | wc -l) kb $(du -sk "$M/ritagli" 2>/dev/null | cut -f1) persi $(find "$M/ritagli" -name '*.facts*' -exec cat {} + 2>/dev/null | grep -o '"lost":[0-9]*' | tr -dc '0-9\n' | sort -n | tail -1)"
done
echo finita
