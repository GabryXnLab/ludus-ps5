# Verifica di O31 (`origin/O1`, commit 9a07374)

Punti 1-3: **tutto verde, per le prove si può unire a `main`**. Nessuna modifica al codice.
`origin/main` (45649a3) è antenato di 9a07374: l'unione è un avanzamento semplice.
Ambiente: VM cloud x86_64, Rust 1.99.0 in radice e 1.100.1 in `desktop/`.

| Comando | `main` (45649a3) | `O1` (9a07374) |
|---|---|---|
| `cargo test --workspace --locked --no-fail-fast`, radice | 909 verdi, 0 rossi, 11 ignorati | 909 verdi, 0 rossi, 11 ignorati |
| lo stesso in `desktop/` (app compresa, `kosmos_guard` verde) | 137 verdi, 0 rossi | 143 verdi, 0 rossi |
| `cargo clippy --workspace --all-targets --locked`, radice | 29 avvisi unici | 29 avvisi unici |
| lo stesso in `desktop/` | 12 avvisi unici | 12 avvisi unici |
| `python3 scripts/agent/impostazioni.py` | verde: 61 nella finestra, 13 da portare | verde: 63 nella finestra, 13 da portare, 29 gruppi di eccezioni |

- Clippy confrontato per file e messaggio: **nessun avviso nuovo**. Nei file di `git diff origin/main...origin/O1` restano
  solo i due di `desktop/panel/tests/it/edit.rs` (`passing a unit value to a function`), già in `main`.
- `desktop/` preparato come in `ludus-verifica-o30.md` (`kosmos` in sola lettura, `libxkbcommon-dev`, `libxkbcommon-x11-dev`).

## Catture (punto 4, commit 9a07374)

Xvfb + lavapipe, `scatta.sh` di Kosmos; immagini in `catture-o31/` (ultimo commit del ramo, **da non unire**).
La demo non basta: non ha righe «serve che giochi tu» (niente avviso) né squadre pronte. I file `dati-*` usano i dati
di prova di `desktop/panel/tests/it/wanted.rs`, salvati in una cartella temporanea (modifica non committata, finestra senza `ludusd`).

- Testi tagliati o sovrapposti e bottoni fuori posto: **nessuno introdotto da O31** (vista grande 1440, colonna 480).
- Avviso: compare in alto nelle due finestre; «Vedi» porta al «Piano di farm» (dalla colonna apre la vista grande) e lo
  toglie; la ✕ lo toglie; al riavvio non torna. Con 4 righe chiude con «E un altro.». In `hsr` di prova non c'è: nessuna riga tua.
- Consiglio e «Da fare per primo» coi dati di prova: **stesso luogo** («Uno») in wuwa, hsr e zzz.
- In demo `hsr` no: il consiglio dice «Caverna di prova · Ci pensa Ludus», la tessera «Nessuna squadra pronta».
- In demo `wuwa` e `zzz` il consiglio è vuoto («Nessun set da consigliare»); `wuwa`: «Di questi non si può dire»; `zzz`: «Niente da farmare».
- Scheda `r1`: «Da farmare» c'è solo in `hsr` (in wuwa e zzz di prova non ha righe). La colonna a 480 non ha il riquadro
  nella scheda del personaggio: ha il bottone «Da farmare: N righe» nell'elenco e l'avviso.
- Già in `main` (catture di confronto): «Wuthering Wav…» tagliato con un gioco solo; la scheda «Limiti» va a capo coi tre giochi.

## Non verificato

- Sulla macchina vera (Wayland, dati veri, `ludusd` acceso): `LUDUS_DESKTOP_WINDOW=studio LUDUS_DESKTOP_TAB=1 cargo run -p ludus-desktop` in `desktop/`.
- Tempo del calcolo del consiglio coi dati veri (qui pochi pezzi: sotto l'attesa della cattura).

## Domande

1. Senza squadra pronta il consiglio dice «Ci pensa Ludus» e «Da fare per primo» dice «Nessuna squadra pronta». Opzioni:
   (a) lasciare, si unisce così (**consigliata**: visto solo in demo); (b) voce a parte: il consiglio dice che manca la squadra.
2. «Da fare per primo» sta sotto tutto l'elenco (con 9-14 righe, oltre 2000 px dal consiglio). Opzioni: (a) voce a parte
   per portarlo sotto «Quale set farmare» (**consigliata**); (b) lasciare.
3. Testi del nucleo, visibili ora nella finestra: «manca 6.3 di crit_rate» (nome interno, punto decimale) e «riesce 0.0%».
   Opzioni: (a) voce a parte per nomi e virgola (**consigliata**); (b) lasciare.
