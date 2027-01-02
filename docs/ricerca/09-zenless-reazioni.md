# R9 — Zenless Zone Zero: come si reagisce a un attacco (1/1/2027)

Quattro ricerche separate. **(s)** = letto solo nell'estratto del motore di ricerca: il sito rifiuta il recupero automatico e non si è
insistito. Quasi nessuna fonte dice la versione. Le soglie in `games/zzz/reactions.json` vengono da qui e si correggono con le misure.

## Ciò che decide l'architettura

- **Dalla versione 3.2 (settembre 2026) l'oro è sempre parata, il rosso sempre schivata**
  ([gematsu](https://www.gematsu.com/2026/08/zenless-zone-zero-version-3-2-update-their-secret-histories-launches-september-9), s). Le guide di prima
  leggono il rosso anche come «punti finiti» ([gcores](https://www.gcores.com/articles/185725), [oneesports](https://www.oneesports.gg/zenless-zone-zero/orange-flashes-red-flashes/)).
- **Viola** = attacco di controllo: il primo colpo non si para e ha un suono suo ([moegirl](https://zh.moegirl.org.cn/%E7%BB%9D%E5%8C%BA%E9%9B%B6/%E6%88%98%E6%96%97), s;
  [tutorial](https://zzz.gachabase.net/tutorials/enemy-intelligence/9995001/control-skills/creator/3.2.12/18533899)). Dalla 3.2 alcuni primi colpi sono oro e si parano
  ([senseos](https://senseos.gg/guides/zenless-zone-zero/zenless-zone-zero-stun-chain-attacks-and-decibels/)). **X dorata** = parata di due agenti di fila (moegirl, s).
- **Il suono non basta a scegliere**: OneDragon usa un campione solo per giallo e rosso, uno per il viola, uno per la X. Un utente Zhihu sente invece
  giallo e rosso diversi ([fonte](https://www.zhihu.com/question/660921924/answer/3559135776), s). Il suono basta a schivare; per parare serve il colore.
- **Nessun progetto trovato legge i punti d'assistenza.** Vanno misurati da zero.

## Parata col cambio

| Cosa | Fonte |
|---|---|
| massimo 6 punti, si parte pieni | [gamerant](https://gamerant.com/zenless-zone-zero-how-perfect-assists-parry/), [kaption](https://kaption.one/news/zenless-zone-zero-beginner-guide-combat-basics/) |
| costo discordante: sempre 1, oppure 2-3 sui colpi pesanti; con 1 punto funziona comunque | [beebom](https://beebom.com/how-use-assists-zenless-zone-zero/), [141store](https://141store.com/blogs/articles/zzz-mechanics-assist) |
| tacche attorno all'icona di cambio, grigie se spese | oneesports |
| dalla 3.2, se un compagno disponibile para, entra lui | [biligame](https://wiki.biligame.com/zzz/%E6%88%98%E6%96%97) |
| chi entra parando è fissato per personaggio; a distanza di norma schiva, ma Nicole para | 141store |
| entrano schivando: Billy, Rina, Grace, Zhu Yuan, Astra Yao; Harumasa discordante; nessun elenco verificato 3.x | [fandom](https://zenless-zone-zero.fandom.com/wiki/Assist/List), s |
| più colpi: i punti si scalano alla prima parata | 141store |
| il seguito è l'attacco base subito dopo | biligame |

**Tasti su PS5: discordanza da sciogliere.** Una fonte dà come predefiniti schivata ✕, cambio R1 e L1
([primagames](https://primagames.com/tips/zenless-zone-zero-complete-controls-for-pc-controller), s); il proprietario ha detto schivata R1 (27/11). Lo dice `owner.jsonl`.
Se la schivata è ✕: dal suono parte subito, dal solo colore resta trattenuta dal guardrail dell'OCR.

## Quando cosa

Parata: oro, punti, in squadra chi stordisce (biligame, [gameranbu](https://gameranbu.jp/zenless/3368ab57ed3a8c16774a)). Schivata: rosso, zero punti, attaccante sotto buff
([gameranbu](https://gameranbu.jp/zenless/c5a1f353f81abe1dddb1), una sola fonte). Ultima, catena, contrattacco e seguito dell'assistenza proteggono (2+ fonti); lo
speciale EX non per tutti. Attacco rivolto ad altri, fuori portata, già invulnerabile → niente: **ipotesi**, nessuna fonte.

## Tempi: nessuna fonte mostra una misura

Schivata perfetta: 0,2 s, 0,5 s o 8-10 fotogrammi secondo la guida. Anticipo del segnale sul colpo: 0,3 s (commento di OneDragon) o 0,5-1 s
([gachia](https://gachia.com/en/zzz/guides/boss-strategy-guide), s). Due schivate di fila, poi una ricarica. Finestra della parata: nessun dato.

## Metodo di OneDragon (GPL-3: si legge, non si copia; `src/zzz_od/auto_battle/`, commit del 31/12/2026)

- Suono: 32 kHz mono, passa-alto 1 kHz, correlazione della forma d'onda su 0,5 s, ogni 20 ms. Lampo: YOLOv8n sull'intero schermo, rosso e giallo, confidenza ≥ 0,9. Precisione e
  latenza non pubblicate. Ricarica 0,3-0,5 s.
- HUD a 1920×1080: in campo (104,40)-(274,110); riserve (559,40)-(662,91) e (741,40)-(844,91), con modelli dei ritratti ≥ 0,8; energia riga y=74, x 379-564; cambio vietato: cerchio
  (1778,967) r30; ultima: cerchio (1778,828) r41. Lettura ogni 0,1 s.
- Scelta: giallo → entra chi stordisce, poi gli altri; rosso o solo suono → schivata. Nessun conteggio dei colpi multipli. Chi non para sta in un elenco scritto a mano.
- Altro metodo per il lampo: colore HSV e forma allungata, rapporto > 10, lato lungo > 300 px
  ([ZenlessZoneZero-Auto](https://github.com/sMythicalBird/ZenlessZoneZero-Auto/blob/HEAD/event_handling/fight/light_detector.py)).

## Allenamento

«Allenamento libero» (menu principale → Altro → Addestramento): non consuma batteria e si scelgono tipo e livello del nemico
([game8.jp](https://game8.jp/zenless/624809), s; [thegamer](https://www.thegamer.com/zenless-zone-zero-unlock-use-training-mode-guide/)). Che il nemico attacchi e che non dia premi
va visto sullo schermo prima di cominciare: nessuna fonte lo dice per la versione attuale.

## Regole del gioco

Un risultato di ricerca segnala che strumenti simili possono violare le condizioni d'uso e portare a sanzioni. È un rischio sull'account principale: in «Domande» di `handoff/traccia-d/PROSSIMO.md`.

## Dal vivo e confronto delle immagini (1/1/2027, pomeriggio)

- **Tasti, letti nella schermata di battaglia**: □ attacco, R1 schivata, △ speciale, L1 cambio, R2 ultima. La discordanza sopra è chiusa; ✕ come secondo cambio lo dice il proprietario, non provato.
- **La croce dorata della nostra registrazione è il lampo oro del gioco**: stessa forma, colore e durata nelle GIF di [hoyolab](https://www.hoyolab.com/article/30591942) e nelle immagini di
  [napgames](https://napgames.jp/zzz/guides/parry/) e [syumitosyokuji](https://syumitosyokuji.site/game_zzz_dpassist/), tutte del 2024. Il proprietario conferma. Nucleo circa (250,235,110), alone arancio.
- «Oro = parabile, rosso = no» dalla 3.2 resta letto solo in estratti di testo. Il rosso non l'abbiamo mai visto. Non si sa se a zero punti il lampo resti oro.
- Le tecniche di controllo mostrano oro solo con certi agenti in squadra ([gachabase](https://zzz.gachabase.net/tutorials/enemy-intelligence/9995001/control-skills/creator/3.2.12/18533899)).
- Video di YouTube: non guardati (antigravity apre solo file locali, scaricarli è vietato dalle condizioni del sito).
- **Allenamento libero**: nemico, livello, movimento, invulnerabilità, energia e punti d'assistenza illimitati si scelgono dalla pausa. All'ingresso nessun costo mostrato.
