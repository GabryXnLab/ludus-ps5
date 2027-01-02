#!/usr/bin/env bash
# app-stop-misura.sh — C3 passo 7: misura tocco su «stop» → risposta, dell'app Ludus sull'emulatore di ludus-pc.
#
#   scripts/agent/app-stop-misura.sh [N]          # N tocchi (default 10); da dev-server
#   LUDUS_APK=<file.apk> …                        # APK x86_64 (default: app/app/build/outputs/apk/release/app-release.apk)
#   LUDUS_SALTA_BUILD=1 …                         # non ricompila ludus-gateway su ludus-pc (usa il binario già lì)
#
# Cosa fa (tutto su istanze di prova, mai sul ludusd di servizio):
#   1. ludusd di prova (~/.local/bin/ludusd, senza PAD/SENSE/CONFIG) su /tmp/ludus-c3.sock, unità ludus-c3-d;
#   2. ludus-gateway di prova (compilato con `-p ludus-gateway`, mai `-p ludusd`) su 127.0.0.1:8788, token di
#      prova in /tmp/ludus-c3-tokens.json, unità ludus-c3-gw;
#   3. emulatore con lease, installa l'APK, abbina con il deep link (10.0.2.2 = loopback di ludus-pc per l'emulatore);
#   4. N tocchi su #stop, legge gli eventi OHOSEV stop.reply / stop.safety, stampa una riga per tocco + riassunto;
#   5. trap: ferma le unità, toglie i file di prova, `pc-app off`, rilascia il lease (anche su errore).
# Esito 0 se tutti gli N stop.reply sono < 1000 ms. Limite: emulatore, gateway e ludusd stanno sulla stessa
# macchina (non misura il 4G né la mesh). Durata attesa: ~3-5 min con il gateway già compilato, fino a ~25 min
# con la target fredda. Non lanciarlo con una corsa sulla PS5 in corso su ludus-pc (l'emulatore pesa: 13 GB di RAM).
set -uo pipefail

N=${1:-10}
case "$N" in ''|*[!0-9]*|0) echo "uso: app-stop-misura.sh [N tocchi > 0]" >&2; exit 2 ;; esac
. "$(dirname "$0")/local.sh"
HOST=$LUDUS_REMOTO_HOST; APPTOOL=$LUDUS_APP_TOOL
PORTA=8788
SOCK=/tmp/ludus-c3.sock
TOKENS=/tmp/ludus-c3-tokens.json
SOGLIA_MS=1000
ROOT=$(git rev-parse --show-toplevel) || exit 2
cd "$ROOT" || exit 2
APK=${LUDUS_APK:-$ROOT/app/app/build/outputs/apk/release/app-release.apk}
[ -f "$APK" ] || { echo "APK assente: $APK (LUDUS_ABIS=x86_64 scripts/agent/app-gradle.sh :app:assembleRelease)" >&2; exit 2; }
command -v "$APPTOOL" >/dev/null || { echo "LUDUS_APP_TOOL ($APPTOOL) non è nel PATH" >&2; exit 2; }

ssh_o=(-o ConnectTimeout=5 -o BatchMode=yes)
oh() { ssh "${ssh_o[@]}" "$HOST" "$@"; }
# systemctl --user via ssh vuole la sessione utente (linger attivo su ludus-pc)
ouser() { oh "export XDG_RUNTIME_DIR=/run/user/\$(id -u); $*"; }
log() { echo "[app-stop] $*" >&2; }

fatto=0
pulizia() {
  local rc=$?
  trap - EXIT INT TERM
  [ "$fatto" = 1 ] && return
  fatto=1
  log "pulizia"
  ouser "systemctl --user stop ludus-c3-gw ludus-c3-d 2>/dev/null; systemctl --user reset-failed ludus-c3-gw ludus-c3-d 2>/dev/null; rm -f $SOCK $TOKENS" >/dev/null 2>&1
  "$APPTOOL" off >/dev/null 2>&1
  "$APPTOOL" lease release >/dev/null 2>&1
  exit "$rc"
}
trap pulizia EXIT
trap 'exit 130' INT TERM

# 1. preparazione: ludus-pc su, emulatore prenotato, gateway compilato
"$APPTOOL" wake >/dev/null 2>&1
oh true 2>/dev/null || { log "ludus-pc non risponde"; exit 3; }
"$APPTOOL" lease wait 30 "app-stop-misura C3" >&2 || { log "lease non ottenuto"; exit 3; }
"$APPTOOL" emu >&2 || { log "emulatore non partito"; exit 3; }
if [ "${LUDUS_SALTA_BUILD:-0}" != 1 ]; then
  log "compilo ludus-gateway su ludus-pc"
  LUDUS_REMOTO_SOLO=1 timeout 1700 scripts/agent/remoto.sh -- cargo build --release -q -p ludus-gateway >&2 \
    || { log "build del gateway fallita"; exit 3; }
fi
GW="\$HOME/$(scripts/agent/remoto.sh --target)/release/ludus-gateway"
oh "test -x $GW" || { log "ludus-gateway non c'è su ludus-pc"; exit 3; }
oh 'test -x $HOME/.local/bin/ludusd' || { log "ludusd non installato su ludus-pc"; exit 3; }

# 2. istanze di prova (nomi propri: mai toccare ludusd.service)
ouser "systemctl --user stop ludus-c3-gw ludus-c3-d 2>/dev/null; systemctl --user reset-failed ludus-c3-gw ludus-c3-d 2>/dev/null; rm -f $SOCK $TOKENS; true" >/dev/null
ouser "systemd-run --user --collect --quiet --unit=ludus-c3-d --setenv=LUDUS_SOCK=$SOCK \$HOME/.local/bin/ludusd" \
  || { log "ludusd di prova non partito"; exit 3; }
for _ in $(seq 20); do oh "test -S $SOCK" 2>/dev/null && break; sleep 0.5; done
oh "test -S $SOCK" || { log "socket di prova non apparso"; ouser "journalctl --user -u ludus-c3-d -n 15 --no-pager" >&2; exit 3; }
TOKEN=$(oh "LUDUS_GATEWAY_TOKENS=$TOKENS $GW token add emulatore" 2>/dev/null)
[ -n "$TOKEN" ] || { log "token di prova non creato"; exit 3; }
ouser "systemd-run --user --collect --quiet --unit=ludus-c3-gw --setenv=LUDUS_SOCK=$SOCK --setenv=LUDUS_GATEWAY_TOKENS=$TOKENS --setenv=LUDUS_GATEWAY_ADDR=127.0.0.1:$PORTA $GW" \
  || { log "gateway di prova non partito"; exit 3; }
sano=0
for _ in $(seq 20); do
  [ "$(oh "curl -fsS http://127.0.0.1:$PORTA/health" 2>/dev/null)" = ok ] && { sano=1; break; }
  sleep 0.5
done
[ "$sano" = 1 ] || { log "gateway: /health non risponde ok"; ouser "journalctl --user -u ludus-c3-gw -n 15 --no-pager" >&2; exit 3; }

# 3. installazione e abbinamento
"$APPTOOL" install-apk "$APK" >&2 || { log "install-apk fallito"; exit 3; }
"$APPTOOL" start >&2 || { log "start fallito"; exit 3; }
sleep 2
# Dopo il boot l'emulatore mostra «System UI/Launcher isn't responding» sopra l'app (misurato 2026-11-27, anche a
# freddo): il dialogo nasconde i testTag. Lo si chiude con «Wait» finché non c'è più (nessun «Wait» nell'app).
chiudi_anr() {
  local _
  for _ in 1 2 3 4; do
    "$APPTOOL" ui --quiet tap "Wait" wait 2 >/dev/null 2>&1 || return 0
  done
}
chiudi_anr
"$APPTOOL" adb shell "am start -a android.intent.action.VIEW -d 'ludus://pair?url=ws%3A%2F%2F10.0.2.2%3A$PORTA&token=$TOKEN' com.nuvyx.ludus" >/dev/null \
  || { log "deep link fallito"; exit 3; }
chiudi_anr
"$APPTOOL" ui --quiet wait 2 tap "#pair-save" wait 3 >&2 || { log "tocco su pair-save fallito"; exit 3; }
stato=$("$APPTOOL" ui wait 1 2>/dev/null | grep -i -m1 'conn')
log "stato dopo l'abbinamento: ${stato:-<#conn non letto>}"
case "$stato" in *[Nn]on\ connesso*|*disconness*) log "app non connessa: misura inutile"; exit 3 ;; esac

# 4. misura
for _ in $(seq "$N"); do
  "$APPTOOL" ui --quiet tap "#stop" wait 2 >/dev/null 2>&1 || log "tocco su #stop fallito"
done
ev=$("$APPTOOL" events 'stop.' 2>/dev/null)
reply=$(awk '/ stop\.reply /{ if (match($0, /ms=[0-9]+/)) print substr($0, RSTART+3, RLENGTH-3) }' <<<"$ev")
safety=$(awk '/ stop\.safety /{ if (match($0, /ms=[0-9]+/)) print substr($0, RSTART+3, RLENGTH-3) }' <<<"$ev")
nr=$(grep -c . <<<"$reply"); ns=$(grep -c . <<<"$safety")

for i in $(seq "$N"); do
  r=$(sed -n "${i}p" <<<"$reply"); s=$(sed -n "${i}p" <<<"$safety")
  echo "tocco $i: stop.reply=${r:--} ms  stop.safety=${s:--} ms"
done
riassunto() { # nome, elenco → n, mediana, max
  local v; v=$(sort -n <<<"$2" | grep .)
  [ -n "$v" ] || { echo "$1: nessun valore"; return; }
  awk -v nome="$1" '{a[NR]=$1} END {m=(NR%2)?a[(NR+1)/2]:(a[NR/2]+a[NR/2+1])/2; printf "%s: n=%d mediana=%.0f ms max=%d ms\n", nome, NR, m, a[NR]}' <<<"$v"
}
riassunto stop.reply "$reply"
riassunto stop.safety "$safety"
echo "limite: emulatore, gateway e ludusd sulla stessa macchina; non copre 4G né mesh"
max=$(sort -n <<<"$reply" | grep . | tail -1)
if [ "$nr" -eq "$N" ] && [ -n "$max" ] && [ "$max" -lt "$SOGLIA_MS" ]; then
  echo "ESITO: OK ($N/$N stop.reply sotto ${SOGLIA_MS} ms)"; exit 0
fi
echo "ESITO: KO (stop.reply letti $nr/$N, max=${max:--} ms, soglia $SOGLIA_MS ms; stop.safety letti $ns)"; exit 1
