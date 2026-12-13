#!/usr/bin/env bash
# Avvia SearXNG su dev-server (docker run manuale, unless-stopped) dietro la mesh. Rieseguibile: ricrea il container
# e tiene la chiave già generata. Uso: infra/searxng/deploy.sh
set -euo pipefail
dir=$(cd "$(dirname "$0")" && pwd)
conf=$HOME/.config/ludus-searxng
mkdir -p "$conf"; chmod 700 "$conf"
[ -f "$conf/secret" ] || { head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n' > "$conf/secret"; chmod 600 "$conf/secret"; }
sed "s/__SECRET__/$(cat "$conf/secret")/" "$dir/settings.yml" > "$conf/settings.yml"
docker rm -f ludus-searxng >/dev/null 2>&1 || true
docker run -d --name ludus-searxng --restart unless-stopped \
  -p ${SEARX_MESH_IP:?indirizzo mesh del server}:8101:8080 -p 127.0.0.1:8101:8080 \
  -v "$conf/settings.yml:/etc/searxng/settings.yml:ro" \
  --cap-drop ALL --security-opt no-new-privileges --memory 512m \
  searxng/searxng:latest
