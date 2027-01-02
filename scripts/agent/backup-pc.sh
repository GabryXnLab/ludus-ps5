#!/usr/bin/env bash
# backup-pc.sh — prima di un'installazione su ludus-pc copia programmi, profili, regole, campioni sonori e dati (i .json, non le foto) in
# ~/.local/share/ludus/backup-<data>-installazione e vi scrive `torna-indietro.sh`, che rimette tutto com'era e riavvia ludusd.
# Da lanciare PRIMA di ogni remoto.sh o deploy-*: quelli sovrascrivono subito la cartella games/ che i programmi vivi leggono.
# LUDUS_QUI=1: lavora sulla HOME di questa macchina (prova).
set -euo pipefail
. "$(dirname "$0")/local.sh"
if [ "${LUDUS_QUI:-}" = 1 ]; then via=(bash -s); else via=(ssh -o ConnectTimeout=10 "$LUDUS_REMOTO_HOST" bash -s); fi
"${via[@]}" <<'REMOTO'
set -euo pipefail
b=$HOME/.local/share/ludus/backup-$(date +%Y%m%d-%H%M)-installazione
[ ! -e "$b" ] || { echo "$b esiste già"; exit 1; }
mkdir -p "$b"
cd "$HOME"
# Percorsi dalla HOME. Se ne manca uno ci si ferma: un backup a metà non è un backup.
voci=(.local/bin/ludus .local/bin/ludusd .local/share/ludus/bin .local/share/ludus/finestra ludus-remoto/main/games ludus-workspace/games)
for v in "${voci[@]}"; do [ -e "$v" ] || { echo "manca ~/$v: backup non fatto"; rm -rf "$b"; exit 1; }; done
tar cf "$b/programmi.tar" "${voci[@]}"
find .local/share/ludus/games -maxdepth 2 -name '*.json' -print0 | tar cf "$b/dati.tar" --null -T -
tar df "$b/programmi.tar" && tar df "$b/dati.tar"
cat >"$b/torna-indietro.sh" <<'RITORNO'
#!/usr/bin/env bash
# Rimette i programmi e i profili di prima. `--dati`: anche inventari, cataloghi e registri, perdendo ciò che è stato letto dopo.
set -euo pipefail
b=$(cd "$(dirname "$0")" && pwd)
cd "$HOME"
systemctl --user stop ludusd
# tar toglie ogni file e lo riscrive nuovo: anche un programma in uso si può rimettere.
tar xf "$b/programmi.tar"
[ "${1:-}" != --dati ] || tar xf "$b/dati.tar"
systemctl --user start ludusd
systemctl --user try-restart ludus-finestra.service
echo "rimesso il backup di $b"
RITORNO
chmod +x "$b/torna-indietro.sh"
du -sh "$b" | cut -f1
echo "ritorno: $b/torna-indietro.sh [--dati]"
REMOTO
