# Ricerca 07 — Honkai: Star Rail (PS5): progressione, farm, relic, UI

> Ricerca del 2026-10-30 per l'obiettivo «builda il personaggio X». Citata come [R7]. Legenda: **[V-dati]** = letto dai
> dati di gioco estratti in [StarRailRes](https://github.com/Mar-7th/StarRailRes) (ultimo commit 2026-09-29, `index_new/en/*.json`,
> scaricati e calcolati in questa sessione); **[V-web]** = riportato da una fonte web citata; **[IPOTESI]** = conoscenza
> generale non verificata. Wiki Fandom, Prydwen, Game8, Icy Veins, Hoyolab rispondono 402/403 al fetch automatico:
> quello che segue da loro viene solo dagli estratti dei motori di ricerca, quindi i numeri di fonte web vanno confermati a schermo.

## 1. Progressione di un personaggio

**Livello e ascensioni.** Cap 20/30/40/50/60/70/80 con 6 ascensioni (livello 80 massimo) [V-web: [Icy Veins](https://www.icy-veins.com/honkai-star-rail/character-leveling)].
Dati `character_promotions.json` [V-dati], per ogni personaggio 6 passi:

| Ascensione | Crediti 5★ | Crediti 4★ | Materiali comuni (drop dei nemici/Cocoon) |
|---|---|---|---|
| 1 | 4.000 | 3.200 | comune, tier basso |
| 2 | 8.000 | 6.400 | comune, tier basso |
| 3 | 16.000 | 12.800 | comune, tier medio + boss |
| 4 | 40.000 | 32.000 | tier medio + boss |
| 5 | 80.000 | 64.000 | tier alto + boss |
| 6 | 160.000 | 128.000 | tier alto + boss |
| **Totale** | **308.000** | **246.400** | |

Totali di materiali per ascendere [V-dati, `character_promotions.json`], Seele/Kafka 5★: catena comune «Thief's Instinct → Usurper's Scheme → Conqueror's Will» 15+15+15
(drop di nemici/Calyx) e **65** del materiale di boss Stagnant Shadow (cfr. 3+7+20+35 in [Icy Veins](https://www.icy-veins.com/honkai-star-rail/character-leveling)). Un 4★ (March 7th): comuni 12/13/12, boss **50**, crediti 246.400.
Un PG nuovo (id 8010) ha 246.400 crediti, 12/13/12 comuni e 28 di boss pur essendo 5★: **le quantità vanno lette per personaggio, non assunte per rarità**. Il boss dipende dal personaggio.

**EXP.** Travel Encounters / Adventure Log / Traveler's Guide = 1.000 / 5.000 / 20.000 EXP [V-web: [GameWith](https://gamewith.net/honkai-starrail/article/show/38426)]; si
ottengono dai Calyx dorati (elenco in `items.json` [V-dati]: Outlying Snow Plains, Cloudford, Dream's Edge, Janusopolis, Graphia Academy,
più Assignment, Daily Training, Embers Exchange, Forgotten Hall). Curva parziale: 1→20 115.000, 20→30 180.000, 30→40 207.000 EXP [V-web: GameWith].
**Totale 1→80: non verificato** (una calcolatrice dà 1.245.000, non affidabile). Il costo in crediti del livellamento è ~0,9 M per 1→80 (887.800 in [AFKGaming](https://afkgaming.com/gaming/honkai-star-rail/honkai-star-rail-21-aventurine-pre-farming-guide-ascension-xp-and-trace-materials)) [V-web, singola fonte].

**Tracce/abilità** (`character_skill_trees.json` [V-dati], Seele 5★, tutto massimizzato): crediti totali **~6,0 M**; materiali: tre tier del
materiale «Arrow…» di Calyx cremisi 36/138/278 (tier alta/media/bassa), comuni 82/112/116, boss del mondo (Stagnant Shadow) 24, **Tracks of Destiny (materiale settimanale) 16**.
Struttura: attacco base max Lv 6; abilità/talento/ultimate/tecnica-speciale max Lv 10 (i +2 da eidolon non sono nei dati);
più nodi «major traces» (1 livello, costo materiale+crediti, es. 4.000/16.000/112.000 crediti) e ~10 nodi «minor traces» statistiche (1.600–36.000 crediti).
L'albero ha prerequisiti (`pre_points`), quindi l'ordine conta. Il 4★ e i personaggi nuovi (path «Elation») hanno totali diversi (8010: 2,4 M).

**Eidolon**: 6 rango, ottenuti con copie del personaggio (Star Rail Pass/Special Pass non entrano nel calcolo materiali) [IPOTESI sul come, i rank sono in `character_ranks.json`].

**Cono di luce** (`light_cone_promotions.json` [V-dati]): ascensione 6 passi, crediti **385.000 (5★), 308.000 (4★), 231.000 (3★)**, materiali di tre tier tipici
(es. 5★: 20/4/12/20/15/14 su sei voci, specifici per cono). Livello con EXP dei Calyx «Aether» (Sparse/Condensed/Refined, 1ª fonte Calyx Backwater Pass ecc.) [V-dati];
sovrapposizione 1→5 con copie dello stesso cono, +25% per rango, senza costo [V-web: [Fandom Light Cone](https://honkai-star-rail.fandom.com/wiki/Light_Cone)].

## 2. Fonti dei materiali e stamina

| Dominio | Costo TP/run | Dà |
|---|---|---|
| Calyx (Golden) | 10 | EXP personaggio (Travel/Log/Guide), EXP/ascensioni cono (Aether), crediti |
| Calyx (Crimson) | 10 | materiali tracce del personaggio (tre tier) |
| Stagnant Shadow | 30 | materiale boss per ascensione |
| Cavern of Corrosion | 40 (a Equilibrium 6) | relic (5★ dal livello 3 in poi) |
| Echo of War | 30, bonus per le prime 3 al mese/settimana | materiale settimanale (Tracks of Destiny e simili) |

[V-web: [Prydwen game modes](https://www.prydwen.gg/star-rail/guides/game-modes), [Icy Veins TP](https://www.icy-veins.com/honkai-star-rail/trailblaze-power), [Fandom TP](https://honkai-star-rail.fandom.com/wiki/Trailblaze_Power)]. Il bonus di Echo of War è «3 a settimana» in fonti diverse
(settimana vs mese non coerente): da leggere a schermo.

- **Stamina**: 1 TP ogni 6 min; cap 300 (180 → 240 in 1.3, 240 → 300 in 3.0) [V-web: Fandom changelog e [Icy Veins](https://www.icy-veins.com/honkai-star-rail/trailblaze-power)]. Oltre il cap si accumula la
  **Reserved TP** (cap 2.400, 1 ogni 18 min, prelievo max 240 alla volta [V-web: [Game8](https://game8.co/games/Honkai-Star-Rail/archives/420191)]; l'esistenza è confermata da `items.json` id 12 [V-dati]). **Fuel**: +60 TP per Fuel (o Stellar Jade) [V-web, singola fonte]; il Fuel esiste (`items.json` id 201, da ricompense di livello) [V-dati]. Immersifier: tetto 12 [V-web].
- **Run multiple**: i Calyx permettono di accodare fino a 6 run (60 TP) senza uscire [V-web: Prydwen/Icy Veins]; per Stagnant Shadow e Cavern **non confermato**. Echo of War: «repeatable» [V-web: Prydwen].
- **Resa per run e per Equilibrium Level**: i Calyx hanno 5 livelli di difficoltà legati all'Equilibrium Level 0–4 (nemici Lv 16–62; crediti per ondata da 9.500 a 24.000 su Bud of Treasures) e la resa sale con il livello [V-web: [Fandom Calyx](https://honkai-star-rail.fandom.com/wiki/Calyx_(Golden):_Bud_of_Treasures_(Great_Mine))]. **Quantità medie per run: non trovate**; vanno lette sulla schermata del dominio (le ricompense sono elencate prima di entrare) o misurate.
- **Sintesi**: tre pezzi del tier inferiore fanno uno del superiore (Omni-Synthesizer) [IPOTESI, non verificata qui]; la catena dei tier è visibile nei dati (es. 36/138/278 sopra).
- **Aree (dove si trovano)**: `items.json` [V-dati] elenca per ogni materiale la «come ottenere» (`come_from`), usabile come tabella materiale → dominio.

## 3. Relic e planar ornament

Dati `relics.json`, `relic_main_affixes.json`, `relic_sub_affixes.json` [V-dati]: 62 set; 6 slot: Head, Hands, Body, Feet (4 pezzi) e Planar Sphere (`OBJECT`), Link Rope (`NECK`) (2 pezzi, ornamento planare). Rarità 2–5★; livello max 6/9/12/**15** (5★ = +15).

**Main stat per slot (5★)** [V-dati]: Head = HP piatto (705,6 a +15); Hands = ATK piatto (352,8); Body = HP%, ATK%, DEF%, CRIT Rate, CRIT DMG, Outgoing Healing, Effect Hit Rate;
Feet = HP%, ATK%, DEF%, SPD (+25,0 a +15); Sphere = HP%, ATK%, DEF%, bonus danno di 7 elementi; Rope = Break Effect, Energy Regeneration Rate, HP%, ATK%, DEF%.
Valori a +15: HP/ATK% 43,2%, DEF% 54%, CRIT Rate 32,4%, ER 19,4%, BE 64,8%, danno elementale 38,9%.

**Substat (5★, 12 possibili, mai uguale alla main stat)** [V-dati]: HP, ATK, DEF piatti e %, SPD, CRIT Rate, CRIT DMG, Effect Hit Rate, Effect RES, Break Effect. Ogni roll ha 3 valori (base, +step, +2·step):
CRIT Rate 2,59–3,24%, CRIT DMG 5,18–6,48%, ATK% 3,46–4,32%, SPD 2,0–2,6, ATK piatto 16,9–21,2, BE 5,18–6,48%. Regola: una substat nuova o un upgrade a +3/+6/+9/+12/+15, 3 o 4 substat di partenza [IPOTESI forte; non confermata dai risultati].

**Funzioni di gioco**: filtri e schemi salvabili (fino a 30) con raccomandazioni per personaggio nelle schermate relic [V-web: [Siliconera 2.0](https://www.siliconera.com/2-0-honkai-star-rail-updates-relic-and-support-character-systems/)]; blocco anti-scarto; **Salvage Relic** → Relic Remains
(5★, `items.json` id 235, da «Salvage Relic» [V-dati]; ~100 Remains per sintetizzare un 5★ [V-web]); 3–4★ → EXP relic. **Non esiste un ottimizzatore completo integrato** (solo raccomandazioni): da non assumere [V-web: assenza nei risultati].

**Scegliere una build**: set e stat prioritarie vengono da guide di personaggio ([Prydwen](https://www.prydwen.gg/star-rail/characters), [Game8](https://game8.co/games/Honkai-Star-Rail), Hoyolab wiki, [HoYoLAB](https://wiki.hoyolab.com/m/hsr/entry/582?lang=en-us)); sono dati che cambiano a ogni patch (aggiornate settimanalmente). Le fonti web non sono concordi sull'importanza «set prima di stat» o viceversa.

**Valutazione generale di un relic** (per l'agente, [IPOTESI di progetto]): `score = Σ peso(stat) × valore_roll/valore_roll_massimo` per le substat; pesi per ruolo (DPS: CRIT Rate/DMG, ATK%, SPD; supporto: SPD, ER, HP%/DEF%, EHR; break: BE, SPD), 0 per le inutili;
la main stat deve essere ammessa per lo slot e nel set voluto; confronto con il relic attualmente equipaggiato nello stesso slot, non soglia assoluta. Rapporto di roll calcolabile dai valori sopra.

## 4. Combattimento e menu

- **Auto-battle e 2×**: si sbloccano dopo il primo Simulated Universe di Herta (tutorial) [V-web: [Prime Games](https://primagames.com/tips/how-to-turn-on-auto-battle-in-honkai-star-rail), [Pocket Tactics](https://www.pockettactics.com/honkai-star-rail/auto-battle)]; boss speciali non ammettono 2×. Opzione «Cast Ultimate During Auto-Battle».
- **Tasti PS5**: Auto-battle = **R1** (proprietario, 2026-10-30; una fonte web dice Touchpad, superata); resto da una sola fonte, da verificare a schermo: Speed-up = R2, Pausa = Options, ruota rapida = L1 [V-web: [Magic Game World](https://www.magicgameworld.com/?p=97707)]. Rimappabili nelle impostazioni controller. Il menu del telefono, i menu Personaggi e la navigazione nell'Interastral Guide **non sono documentati** nelle fonti trovate: l'agente li impara a schermo.
- **Ordine dei turni**: barra azione per velocità (SPD); mostrata nella UI di battaglia [IPOTESI standard]. Quando l'auto non va bene: boss con meccaniche, mosse ultimate da scegliere, battaglie dove serve controllare i bersagli [IPOTESI].
- **Flusso per potenziare** [IPOTESI sul layout, dall'uso comune]: Menu → Personaggi → scheda personaggio con Dettagli / Tracce / Eidolon / Cono di luce / Relic; Level Up usa gli EXP item e i crediti, Ascend richiede i materiali di §1. Avviare un dominio: Interastral Guide → Survival Index → scegliere dominio → Teleport → scelta squadra → Challenge [V-web: Icy Veins su teleport dal menu e dalla mappa].

## 5. Implicazioni per Ludus

1. **Dati, non codice, in `workspace/games/hsr/knowledge/`**: tabelle (JSON/CSV) per ascensioni, costi tracce, costi cono, main/sub stat dei relic, domini (costo TP, che materiali dà), parametri stamina. Origine: estratti dai dati di gioco (§1), con versione e data in testa a ogni file.
2. **Per personaggio, i fabbisogni vanno presi dal gioco stesso** (la schermata Ascend/Traces mostra materiale e quantità) più che da una tabella: ogni PG ha le sue quantità.
3. **Skill di calcolo puro, generica per ogni gioco**: `fabbisogno − inventario → run necessarie → TP → giorni` con ingredienti: obiettivo (voce→quantità), inventario (voce→quantità), tabella fonti (voce → fonte, TP/run, resa media), regole di ricarica (rate, cap). Nessun nome di HSR nel codice.
4. **Resa per run da misurare**: non esiste in nessuna fonte web trovata; l'agente la ricava dalle schermate delle ricompense del dominio e dalla propria media su run reali, e la salva nella conoscenza.
5. **Sintesi dei tier**: modellarla come regola dichiarativa (3→1), così il calcolo ripartisce fabbisogno tra tier (da verificare a schermo).
6. **OCR a schermo**: inventario (quantità e nome), costo/crediti richiesti, TP corrente e tempo al prossimo punto, ricompense del dominio, main stat/substat/livello del relic, livello e ascensione attuali. Le quantità vanno lette dallo stesso schermo che le mostra.
7. **Riconoscimento schermate** con dHash (già in `ludus-sense`, F1.9): hub personaggio, scheda tracce, ascensione, dominio, risultati, relic, inventario.
8. **Jev (decisore rapido)**: scelte chiuse a bassa latenza: «quale schermata/stato è questo», «il relic è migliore di quello equipaggiato», «conviene Auto o manuale in questo turno»; non per il calcolo (deterministico) né per leggere numeri.
9. **DeepSeek**: pianifica la sequenza («prima ascendi, poi tracce, poi relic»), sceglie la build da una guida letta a schermo/in rete, gestisce eccezioni.
10. **Relic, valutazione generale** (§3): una sola funzione pesata sulle substat + tabella pesi per ruolo, **generata dall'agente** dalla guida del personaggio, non scritta a mano per PG. Il punteggio resta una proposta: l'agente conferma sul relic equipaggiato.
11. **Guide di build**: prelevarle dal web al momento (cambiano a ogni patch) e salvarle in `knowledge/` con data; non incorporare liste di personaggi.
12. **Stamina e acquisti**: mai usare Fuel / Stellar Jade / Star Rail Pass senza conferma del proprietario (regola 2: nessun acquisto/modifica di account); calcolare solo con TP naturali e Reserved.
13. **Run multiple e auto-battle**: preferire l'accodamento di run se la schermata lo offre (meno input); altrimenti ciclo di battaglie in auto con 2×. Il mapping tasti PS5 va verificato in impostazioni prima di usarlo.
14. **NON scrivere a mano**: guide di personaggio, set consigliati, tabelle di drop medi, flusso completo dei menu, tutorial di combattimento, logiche per boss. Sono ciò che il sistema generalista deve costruirsi da solo con l'uso e salvare come conoscenza; il kit base (percezione, controller, calcolo, OCR, Jev/DeepSeek) vale per qualunque gioco.
15. **Cosa misurare in F-HSR** (per [R7] → `docs/MISURE.md`): tempo per run di dominio con 2×, TP/ora reali, tempo per navigare un menu, accuratezza dell'OCR su inventario e relic.
16. **Guide di build da siti catalogo** (proprietario, 2026-10-30): siti come [Game8](https://game8.co/games/Honkai-Star-Rail/archives/409604) catalogano ogni personaggio con stat consigliate, priorità e livelli delle tracce, set di relic/ornament e main stat per slot. Sono la fonte da cui l'agente ricava i pesi del punto 10. Game8 risponde con una verifica JavaScript di AWS WAF (`202`, pagina vuota a `curl`, misurato 2026-10-30): serve un browser headless vero, non un fetch HTTP.
17. **Situazione chiara come stato persistente**: tre tabelle che l'agente tiene aggiornate leggendo il gioco: *personaggi posseduti* (livello, ascensione, tracce, cono, relic equipaggiati), *inventario relic* (set, slot, main stat, substat, livello, bloccato, chi lo indossa), *fabbisogno per personaggio* (dalla guida: set, main stat per slot, substat utili con peso, tracce da portare a che livello). Il piano di build e lo scarto si calcolano da queste tre, non dalla schermata del momento.
18. **Conservazione dei relic su tutti i personaggi** (proprietario): un set serve spesso a più personaggi con main stat e substat diverse. Un relic si scarta o si consuma come esperienza solo se non è utile a **nessun** personaggio posseduto che usa quel set (o un set compatibile): il punteggio è il massimo sui fabbisogni di tutti i posseduti, non quello del personaggio in build. Nel dubbio si blocca (lock) e si tiene. Spostare un relic già indossato da un altro personaggio è una scelta che pesa su entrambi: va confrontata, non fatta di passaggio.

## Non verificato

EXP totale 1→80; resa media per run per Equilibrium Level; moltiplicatore e menu delle run multiple per Stagnant Shadow/Cavern; tasti PS5 oltre alla singola fonte; menu e navigazione delle schermate; Omni-Synthesizer (3→1, rapporti); regole +3/+6… e numero di substat iniziali dei relic; durata e tipo del limite di Echo of War; esistenza di funzioni di ottimizzazione relic; stato della versione (il gioco è alla 4.x; i dati di gioco usati sono di fine settembre 2026).
