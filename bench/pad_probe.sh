#!/usr/bin/env bash
# F0.4 su ludus-pc: lettore SDL nel Flatpak di chiaki-ng, poi il pad uinput, poi il confronto.
# Nessuno stream aperto: i valori non arrivano alla PS5. Uso: bench/pad_probe.sh [cartella output]
set -euo pipefail
cd "$(dirname "$0")"
out=${1:-$HOME/.cache/ludus-f04}
mkdir -p "$out"
app=io.github.streetpea.Chiaki4deck
flatpak run --command=python3 "$app" - 14 < sdl_reader.py > "$out/lettura.jsonl" 2> "$out/lettura.err" &
lettore=$!
sleep 3
python3 pad_probe.py --attesa 2 > "$out/probe.jsonl"
wait "$lettore"
python3 pad_probe.py --confronta "$out/lettura.jsonl" --creato "$out/probe.jsonl" | tee "$out/esito.json"
