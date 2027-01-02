# DESIGN.md — Linguaggio visivo di Ludus (Desktop)

Questo documento definisce il linguaggio visivo e d'interazione di `ludus-desktop`, costruito interamente sui token e sulle primitive di **Kosmos** (`presets::athena()`, chiaro e scuro). Un altro agente (Claude) che corregge difetti o rifinisce schermate riusa questi pattern e token senza introdurre stili paralleli.

## 1. Principi visivi

- **Strumento da esperto, non vetrina generica**: l'utente conosce bene i propri giochi e usa la vista grande su monitor ampio (1440×900, 1920×1080) per ispezionare, modificare e confrontare prima di confermare. Ogni pixel lavora per chiarezza, densità leggibile e orientamento immediato.
- **Ogni vista ha la forma dei suoi dati**: niente blocchi identici ripetuti ovunque.
  - **Roster personaggi** (colonna sinistra): voce fissa «Panoramica» in cima (selezionata quando nessun personaggio è aperto, per tornare in un clic alle etichette globali), ricerca, filtro (`Tutti` / `Modificati` / `Senza guida`), ordinamento (`Qualità` / `Fortuna`, dal peggiore o dal migliore) ed elenco compatto per 60+ voci con volto, elemento, segnale di personalizzazione e le due pillole distinte (`quality_pill` + `luck_pill`).
  - **Scheda personaggio** (colonna centrale): sezioni visivamente distinte in base alla semantica:
    - *Testata e plancia a due assi*: identità del personaggio + `ProgressRing` complessivo + `StatRow` (crescita / totale) + comando primario sempre presente **«Builda e migliora»** (`Shell::improve_role`), seguita da due pannelli complementari affiancati (`Level::Raised`): a sinistra **Equipaggiamento** (`IconName::Gauge` + `ProgressBar` + tessera del **1° da sostituire** `Game::quality.weakest_of` con badge `Ripiego` se `stopgap`, i suoi due numeri e comando «Migliora»); a destra **Fortuna secondarie** (`IconName::Dices` + `RangeBar` centrata su 50 con fascia di normalità 35–65, calcolata sulla modalità in vista via `Game::quality.of_role(role, mode)`, motivo `why` in chiaro se assente, spiegazione `MEANING` visibile dove si legge il numero e `Popover` con le fonti delle probabilità).
  - **Builda e migliora** (`views/improve/`, condivisa tra colonna da 480 px e area centrale della vista grande; più `improve::last` nella scheda «Potenziamento» della colonna): flusso in tre fasi visivamente distinte:
    - *Prima* (`before.rs`): plancia previsione a tre colonne adattive (`Oggi` → `Solo scambi` gratis → `Con potenziamenti`, con `Spinner` e badge «Aggiorno i conti…» mentre una proposta più nuova è in calcolo ma i numeri vecchi restano leggibili); **ponte di comando a due corsie affiancate** che separa fisicamente e visivamente *Prova senza spendere* (`IconName::FlaskConical`, badge `Gratis`, nessuna risorsa consumata) da *Potenzia nel gioco* (`IconName::Flame`, badge `Spende risorse`, spesa massima in chiaro e conferma obbligatoria `overlays::open_confirm` con `.danger()`), mostrando i motivi `panel.blocked()` direttamente accanto al comando spento; **cruscotto budget e limiti** per TUTTE le risorse della proposta (con tetto, `Nessun limite` e `Non dichiarata · non la spende`, mai filtrate via; massimo spendibile, tetto, posseduto o «non letto» in `Ink::Fg3` mai `0`, avviso se oltre il posseduto, barra di pressione, livellamenti completi attivi, avviso `NO_LIMIT` se nessun limite frena il giro, azioni rapide per mettere/togliere un tetto e cursori riusati direttamente da `views/limits.rs`); **pezzi da provare** divisi nettamente tra card in evidenza *Inclusi in questo giro* (`0..fit`, con probabilità a `ProgressBar`, guadagno medio, sfidante e costo) e lista compatta attenuata *Fuori dai limiti attuali* (`fit..`); **pezzi degli altri personaggi** con `Switch` (`others.take`, spento di partenza), chip cliccabili con scudo per proteggere chi si vuole (`others.spare`, senza campi di testo per la colonna) e schede di trasferimento (`offer.takes`) con guadagno/perdita, sostituto (o «Resta col posto vuoto») e tasto rapido «Proteggi».
    - *Durante* (`run.rs`): banner vivo (`CardAura::Accent`) con `Spinner` (o `Hourglass` se `stopping`), avanzamento pezzi/scambi, comando `Command::Halt` («Ferma dopo questo passo», spiegando che finisce il passo in corso), consumo per risorsa contro il tetto e lista live di potenziamenti e scambi.
    - *Dopo* (`run.rs`): esito in chiaro (`Callout` per `Close::Done` / `Open` / `Doubt`, o `Prova senza spesa` se `dry`), confronto *Prima → Dopo* con delta, spesa contro tetto, dettaglio pezzo per pezzo (livello `from → to`, punteggio, secondarie uscite, costo speso, stato `Indossato` / `Non è bastato`), scambi eseguiti e azioni contestuali (ripresa che nomina personaggio e pezzi rimasti, elencati sotto, + `Chiudi lavoro` con conferma che invita a guardare prima il gioco se rimasto a metà, oppure `Prepara un altro giro` se concluso).
    - *Barra modalità*: selettore di profili (`ModeTab`) con stato «In uso», rinomina inline, aggiunta/rimozione immediata e (quando ci sono più modalità) provenienza della scelta (`Chosen`: utente con comando «Ridai alle squadre», squadra `#N` con compagni e rimando alla vista Squadre, oppure nessuna squadra).
    - *Pezzo principale* (`studio/lead.rs`, solo dove il profilo lo prevede): tessera dedicata per il consigliato (`1° · Consigliato`) con immagine e possesso, righe ordinate per le alternative, badge «2 posti · secondo libero» se `doubled`, `Callout::warning` con la conseguenza sugli scarti quando nessuno è voluto, e galleria filtrabile a 2 colonne per le 35–45 alternative (salvataggio via `Panel::set_leads`, reset via `GearField::Leads`).
    - *Set voluti*: fila prioritaria numerata (`1°`, `2°`…) con riordino ↑/↓ e picker espandibile per gli altri set.
    - *Principali per posto*: `Grid` modulare adattiva a 2-3 colonne (una mini-card per slot), con scelte ordinate sopra e cluster di aggiunta rapida sotto.
    - *Pesi secondarie*: banco di fader `ControlledSlider` (rilascio differito), ordinato per peso calcolato così nessuna riga salta durante la regolazione; pesi a 0 attenuati in `fg3`.
    - *Armi / Coni*: lista prioritaria con badge di possesso (`×N` / `0` / `—`) e picker ricercabile per cataloghi fino a ~30 voci.
    - *Soglie*: misuratori di obiettivo con `NumberInput` + barra di raggiungimento rispetto alla build proposta (`Ok` / `Warn` / motivo in chiaro).
  - **Ispettore vivo** (colonna destra): visibile accanto a un personaggio aperto e anche nella panoramica appena nasce una bozza (es. cambio della scelta etichette): *Anteprima bozza* in cima quando attiva (con `CardAura::Accent`, conteggi dei pezzi che passano a «da bloccare» / «da scartare» / «senza verdetto», eventuale avviso etichette non lette, build che cambiano e comandi Salva/Scarta); quando nessun personaggio è aperto e cambia `Scope`, scheda contestuale *Regola etichette in bozza*; con personaggio aperto, *Build proposta* (Oggi → Proposta, `Callout::warning` se manca il pezzo principale `BuildView::lead`, e pezzi da cambiare con entrambi i numeri) e *Pezzi indossati* (aperti di partenza e collassabili) con `quality_pill` + `luck_pill_with_why`, `why` in chiaro se la fortuna manca, badge `1° da sostituire` + `Ripiego` + «Migliora» sul peggiore, `Callout::error` riassuntivo e pillola `Rarità da scartare` (`Tone::Err`) sui pezzi `PieceRow::junk`.
  - **Piano di farm** (`studio_tab == 1`): vista a tutta larghezza pensata per il gioco intero, senza colonna personaggi: KPI di sintesi (`Grid` a 3 colonne), *Hero Card* per il dominio «Da fare per primo» (`next == true`), griglia a 2 colonne per gli altri domini con barra di priorità, set, personaggi beneficiari cliccabili e squadra ordinata (o avviso chiaro se manca).
  - **Squadre** (`studio_tab == 2`): lavagna tattica a tutta larghezza (forma distinta dal farm):
    - *Plancia di copertura elementale*: riepilogo (numero squadre, elementi coperti su totale, forza massima), elementi coperti col numero di squadra (`#1`, `#2`…) e `Callout::warning` per gli elementi scoperti (`uncovered`).
    - *Avviso bozza*: se c'è una bozza aperta, `Callout::info` esplicito perché le squadre mostrate riflettono ancora le scelte salvate.
    - *Squadra #1* (`CardAura::Accent`): intestazione con trofeo, elementi colpiti (`hits`) con icone in linea e forza ad anello (`ProgressRing::label(false)`), seguita dalle tessere membro affiancate in riga uniforme (`Row` con `Items::Stretch`, stessa altezza).
    - *Squadre #2..#N* (fasce a tutta larghezza): distinguono subito gli elementi nuovi aggiunti (`adds`, in `Tone::Accent`) da quelli già coperti (`hits` residui, `Tone::Neutral`), forza e tessere membro.
    - *Tessere membro* (`Level::Raised`, cliccabili → aprono la scheda del personaggio in `studio_tab = 0`): ritratto, nome completo **mai troncato**, forza (stesse soglie 0–100), ruoli (`does`), modalità se non principale (o se scelta a mano `by_hand`) e sostituzione (`instead_of`, col ritratto e nome completo). Fonte (`source`) in `Ink::Fg3` in fondo alla fascia.
  - **Classifica pezzi** (`studio_tab == 3`, `studio/ranking.rs`): registro analitico a tutta larghezza per tutti i pezzi del gioco (fino a ~2.500+ voci, impaginato a 25 righe con `Pagination` per scorrimento fluido):
    - *Banda spiegazione e fonti*: mostra `ludus_panel::quality::MEANING` e le fonti delle probabilità (`Game::quality.sources`), oppure `no_odds_callout()` se il gioco non ha probabilità (mai soli trattini).
    - *Striscia KPI* (4 metriche): pezzi in elenco (indossati/liberi), qualità media con minimo–massimo, fortuna media con conteggio misurabili, primi da sostituire con ripieghi e non giudicati (`unjudged`).
    - *Barra filtri*: `Which` (`Indossati` / `Liberi` / `Tutti`), `By` (`Punteggio` / `Fortuna`), verso (`Dal peggiore` / `Dal migliore`), filtro rapido «Solo 1° da sostituire» e ricerca testuale istantanea per pezzo, personaggio, set o posto.
    - *Righe a colonne allineate*: posizione `#N`, pezzo (icona, posto, set, livello, pillole `1° da sostituire`, `Ripiego`, `Libero`), tessera personaggio cliccabile (apre la scheda in `studio_tab = 0`; indica «Indossa» o «Serve di più a»), colonna **Punteggio** (`quality_pill` + `ProgressBar`), colonna **Fortuna** (`luck_pill_with_why` + `RangeBar`, oppure motivo `why` in chiaro), azione «Migliora» (`Shell::improve_role`) sui pezzi indossati o «Scheda» sui liberi.
  - **Impostazioni** (`tab == 4` nella colonna da 480 px, `studio_tab == 4` in Studio, `views/settings.rs`; raggiungibile via `LUDUS_DESKTOP_TAB=4` o `LUDUS_DESKTOP_TAB=impostazioni`): generata interamente dal catalogo `panel.settings_page(&ludus_settings::catalog())`, senza elenchi scritti a mano.
    - *Semplici in vista, Avanzate chiuse*: le voci `Level::Simple` sono subito visibili; le `Level::Advanced` stanno in un `Collapsible` «Avanzate» chiuso di partenza; la ricerca `page.search` in Studio trova anche le avanzate (ignorando maiuscole e accenti) e le segna col badge `Avanzata`.
    - *Carta di ogni voce*: nome, spiegazione, valore leggibile (`row.text`), origine (`Scelta tua` / `Consigliato` / `Schermata dedicata` / `File illeggibile`), fonte (`setting.source`), quando vale (`row.when()`), conversione (`row.note`), ripristino singolo (`reset_setting`), più `Callout` dedicati per file illeggibile (`row.broken`, controlli spenti), valore salvato rifiutato (`now.refused`) e consiglio aggiornato «da X a Y» (`now.advice_was`).
    - *Cinque tipi dal catalogo*: interruttore (`Switch`), numero (in Studio `NumberInput` + selettore esplicito per `empty`; nella colonna da 480 px senza tastiera: selettore esplicito per `empty` + `ControlledSlider` salvato al rilascio + passi `−`/`+`), scelta (`Segmented::wrap`), elenco ordinato (righe `1°`, `2°`… con ↑/↓/✕ e aggiunta inline in Studio), schermata dedicata (`row.opens()` → porta a `limiti` o `personaggio`).
    - *Bozza delle scelte*: le voci `Place::Choices` aprono la bozza esistente e mostrano `studio::preview_card` in cima alla pagina con «Salva scelte» e «Scarta».
  - **Limiti di spesa** (`tab == 3` nella colonna da 480 px, `studio_tab == 5` in Studio, `views/limits.rs`; raggiungibile via `LUDUS_DESKTOP_TAB=limiti`): mostra OGNI risorsa di `game.caps()` con i tre stati distinti (`Cap::Max`, `Cap::Unlimited`, `Cap::Undeclared`) sia per singola ricerca sia nelle ultime 24 ore, i «Livellamenti completi» (ricerca + 24 ore) con la conversione `game.levelings_note(n)` sempre accanto, l'avviso esplicito quando nessun limite è attivo (`NO_LIMIT`: il potenziamento non parte), l'errore di file illeggibile (sola lettura) e la sezione «Prudenza».
  - **Nessun personaggio aperto**: panoramica operativa del gioco: KPI (personaggi letti, equipaggiamento medio, fortuna media, domini di farm), accesso rapido a Classifica pezzi e Piano di farm, eventuale `no_odds_callout()` e `Callout::error` per i personaggi che indossano pezzi di rarità da scartare (`Verdicts::junk`, cliccabili per aprire la scheda), plancia delle etichette sui pezzi liberi (`Game::verdicts`) con il selettore modulare a due scelte affiancate (`views/studio/scope.rs`: «Tutti quelli del gioco» vs «Solo i miei», con numero di personaggi, barra di copertura, spiegazione che build/squadre/punteggi restano sui posseduti, stato salvato/bozza, reset singolo e `Callout::error` se `Game::book()` è illeggibile), ripartizione a 4 fasce (con freccia `→ N` in bozza sui totali che cambiano) e motivi completi per i pezzi senza verdetto, personaggi prioritari cliccabili con qualità, fortuna e 1° pezzo da sostituire.

## 2. Palette e ruoli semantici (solo token Kosmos)

Tutti i colori vengono da `Kosmos::get(cx).palette()` tramite i componenti Kosmos (`Tone`, `Ink`, `Level`, `CardAura`). Mai valori `rgb`/`hsla` o pixel liberi in `src/views/`.

### Origine dei valori (`Origin`)
Ogni valore modificabile dichiara a colpo d'occhio la sua provenienza con lo stesso codice visivo ovunque (`views::studio::origin_pill`):

| Origine | Etichetta | Tono Kosmos | Icona | Significato |
|---|---|---|---|---|
| `Origin::Guide` | `guida` | `Tone::Neutral` | `BookOpen` | Consigliato dal gioco o dalla guida |
| `Origin::Calculated` | `calcolo` | `Tone::Highlight` | `Cpu` | Ricavato matematicamente dal software |
| `Origin::Yours` | `scelta tua` | `Tone::Accent` | `Pencil` | Modificato dall'utente (mostra «prima» e reset singolo) |
| `Origin::Silent` | `nessuna guida` | `Tone::Unknown` | `CircleDashed` | Nessuna raccomandazione disponibile |

### Qualità e Fortuna (distinte anche senza colore)
Qualità (quanto rende l'equipaggiamento) e Fortuna (quanto sono usciti bene i tiri delle secondarie, 50 nella norma) usano **icona, forma geometrica e scala semantica separate**:

| Grandezza | Icona fissa | Forma di lettura | Scala semantica (`Tone`) | Helper riusabili (`views/mod.rs`) |
|---|---|---|---|---|
| **Qualità / Punteggio** (0–100) | `IconName::Gauge` | `ProgressBar` (0→100, più pieno = meglio) | `< 40` `Err`, `40..70` `Warn`, `≥ 70` `Ok`, `None` `Unknown` | `quality_pill`, `score_pill`, `score_tone` |
| **Fortuna secondarie** (0–100) | `IconName::Dices` | `RangeBar` (0..100 con fascia normale `35..65` attorno a 50) | `< 30` `Warn`, `30..70` `Neutral`, `≥ 70` `Highlight`, `None` `Unknown` | `luck_pill`, `luck_pill_with_why`, `luck_range_bar`, `luck_tone`, `luck_meaning_popover`, `no_odds_callout` |

- **Valori non letti / ignoti**: sempre `«—»` in `Ink::Fg3` o `Tone::Unknown`, mai `0`.
- **Motivo mancante (`LuckView::why`)**: quando `points` è `None`, il motivo si legge sia inline (sotto la pillola o il pezzo) sia nel `Popover` aperto cliccando `luck_pill_with_why`.
- **Gioco senza probabilità (`Game::quality.sources.is_empty()`)**: mostrato sempre con `no_odds_callout()` (o nota esplicita), mai soli trattini muti.
- **Spiegazione (`ludus_panel::quality::MEANING`)**: sempre visibile dove si legge il numero della fortuna (scheda personaggio, classifica pezzi, colonna da 480) e nel `Popover` «Cos'è».
- **Primo pezzo da sostituire e ripiego**: `RankRow::first` → pillola `1° da sostituire` (`Tone::Warn`, `IconName::Target`); `RankRow::stopgap` → pillola `Ripiego` (`Tone::Err`, `IconName::TriangleAlert`).
- **Anteprima bozza (`Preview`)**:
  - `lock` → `Tone::Ok` (se > 0), `discard` → `Tone::Warn` (se > 0), `leave` → `Tone::Unknown` (se > 0).
  - `EffectView::note` è sempre mostrata in `Callout::warning` prima dei cambiamenti, così «0 cambiamenti» non è mai fuorviante.
  - Variazioni build (`before → after`): miglioramento `Tone::Ok`, peggioramento `Tone::Err`, invariato `Tone::Neutral`.

### Stati dei limiti per risorsa (`Cap`, condivisi tra `views/limits.rs` e `views/improve/before.rs`)
I tre stati di `Cap` usano icona, tono e testo sempre distinti (anche senza colore); «non dichiarata» non viene mai presentata come «senza limite» (`views::limits::cap_badge`):

| Stato (`Cap`) | Etichetta | Tono Kosmos | Icona | Significato |
|---|---|---|---|---|
| `Cap::Max(n)` | `Tetto: {n}` | `Tone::Accent` | `Gauge` (24h: `Clock`) | Limite numerico esplicito, regolabile con cursore (e campo numerico in Studio) |
| `Cap::Unlimited` | `Nessun limite` | `Tone::Warn` | `Infinity` | Scelta esplicita dell'utente: spendibile senza tetto dedicato |
| `Cap::Undeclared` | `Non dichiarata · non la spende` | `Tone::Unknown` | `Ban` | Risorsa mai dichiarata nei limiti: Ludus non la spende e lascia fuori i pezzi che la richiedono |

### Gerarchia delle superfici (`Level`)
- Fondo finestra: `Level::Bg` (`p.bg`).
- Pannelli / card principali: `Card::new().level(Level::Surface)` (default).
- Card annidate dentro una card (es. tessere dei pezzi o sotto-blocchi in una Hero Card): `Card::new().level(Level::Raised)` — evita «bianco su bianco» nel tema chiaro.
- Card in evidenza unica per vista (Anteprima Bozza attiva; Dominio «Da fare per primo» nel Farm): `Card::new().aura(CardAura::Accent)`.

## 3. Tipografia, ritmo e misure

- **Tipografia**: ruoli Kosmos (`Text::h1`/`h2`/`h3`, `Text::body`, `Text::caption`, `Text::numeric` / `.mono(true)` per tutti i punteggi, pesi, delta, energie e soglie, così i numeri restano tabulari e allineati).
- **Spaziatura**: solo scala `Spacing::{S0_5, S1, S2, S3, S4, S6}` (passo base 4 px).
  - Tra sezioni maggiori: `S4` (16 px) o `S6` (24 px).
  - Dentro una card: `S2` (8 px) o `S3` (12 px).
  - Tra icona e testo inline: `S1` (4 px) o `S2` (8 px).
- **Proporzioni della Vista Grande**:
  - Barra superiore fissa con selettore gioco, tab (`Personaggi` / `Piano di farm` / `Squadre` / `Classifica` / `Impostazioni` / `Limiti`), stato bozza/ricerca, storia (`Annulla`/`Ripeti`), ripristino globale e `ThemeToggle`.
  - Nella colonna stretta (480 px), le 5 schede (`Personaggi` / `Da migliorare` / `Potenziamento` / `Limiti` / `Impostazioni`) usano `Segmented::wrap(true)` per non sforare in larghezza, e nessun campo richiede tastiera (solo clic, selettori e cursori salvati al rilascio).
  - Colonna sinistra (Roster): `Extent::Units(78)` (312 px).
  - Colonna centrale (Scheda): `.grow().no_min_w()` (~688 px a 1440 px; ~1168 px a 1920 px).
  - Colonna destra (Ispettore): `Extent::Units(98)` (392 px).
  - Breakpoint di contenitore tramite `Grid` 12 colonne: a 1440 px le principali stanno in 2 colonne e i pesi in 1 colonna ampia; a 1920 px le principali passano a 3 colonne e i pesi a 2 colonne.

## 4. Interazione, conferme e prestazioni

- **Calcoli fuori dal filo UI**: ogni mutazione passa da `shell.edit(|p| …, cx)` che lancia `Panel::job` sul background executor.
- **Cursori al rilascio**: i `ControlledSlider` dei pesi secondari aggiornano solo `StudioState::dragging_weights` durante `on_change` per feedback immediato; la bozza viene aggiornata solo in `on_release`.
- **Conferme distruttive e irreversibili**: «Ripristina personaggio» (`reset_role`), «Ripristina tutto» (`reset_all`), «Parti davvero» in *Builda e migliora* (mostra personaggio, spesa massima per risorsa, tetto, posseduto e irreversibilità) e «Chiudi lavoro» su un potenziamento rimasto a metà o con dubbi (invita esplicitamente a guardare prima il gioco) chiedono conferma con `overlays::open_confirm` e `Confirm::danger()`.
- **Accessibilità & movimento**: contrasto garantito dai token Kosmos (chiaro e scuro), label accessibili su tutti gli `IconButton`, `ControlledSlider`, `NumberInput` e `Field`; animazioni affidate ai soli componenti Kosmos (`ProgressBar::id`, `Collapsible`, `Spinner`), che rispettano automaticamente `Motion` e movimento ridotto.

- **Finestre**: si aprono con `gpui_kit::open_window`, mai `cx.open_window`: senza lo stato dei componenti la prima conferma chiude il programma.

## 5. Dove vivono componenti e helper riusabili

- `desktop/app/src/views/mod.rs`: `thumb`, `tagged`, `tagged_line`, `score_pill`, `quality_pill`, `score_tone`, `luck_pill`, `luck_pill_with_why`, `luck_range_bar`, `luck_tone`, `luck_meaning_popover`, `no_odds_callout`, `compare_roles`, `shown_game`, `tone` (condivisi tra colonna da 480 e vista grande).
- `desktop/app/src/views/limits.rs`: vista «Limiti» (colonna 480 e Studio `studio_view`), badge 3-stati (`cap_badge`) e cursori riusabili (`cap_slider`, `pieces_slider`, `chance_slider`, `slider_line`) condivisi con «Builda e migliora» (`shell.drag_limits` al movimento, `shell.release_limits` al rilascio: se non si può scrivere torna il valore di prima; transizioni di stato e 24h via `shell.edit_limits`).
- `desktop/app/src/views/settings.rs`: pagina «Impostazioni» dal catalogo (`narrow_view` solo mouse per la colonna da 480 px e `studio_view` con ricerca testuale `page.search` e `NumberInput` per Studio), con anteprima bozza inline (`studio::preview_card`) per le voci `Place::Choices`.
- `desktop/app/src/views/improve/`: pagina «Builda e migliora» (`page`, `last` in `mod.rs`; proposta interattiva in `before.rs` con tutti e tre gli stati `Cap`; stato in corso e resoconto finale in `run.rs`; conferme irreversibili in `confirm.rs`).
- `desktop/app/src/views/studio/mod.rs`: barra superiore (6 schede + badge potenziamento attivo), `origin_pill`, `was_note`, `reset_field_button`, `confirm_reset_role`, `confirm_reset_all`.
- `desktop/app/src/views/roles.rs`: elenco personaggi nella colonna da 480 con ordinamento Qualità/Fortuna, entrambi i numeri e 1° pezzo da sostituire.
- `desktop/app/src/views/role.rs`: il personaggio nella colonna da 480. Sola lettura più il cambio di modalità; comando primario «Builda e migliora» nella testata, plancia Qualità/Fortuna (con `of_role(role, mode)`, `MEANING` e 1° da sostituire + «Migliora») e pezzi con entrambi i numeri.
  Un elenco solo, un'origine nel titolo; accanto alla riga solo se è diversa.
- `desktop/app/src/views/weakest.rs`: classifica completa dei pezzi nella colonna da 480 (`Which`, `By`, peggiori/migliori, impaginazione `Pagination`, apertura scheda personaggio, «Migliora»).
- `desktop/app/src/views/studio/roster.rs`: voce «Panoramica», filtro, ordinamento Qualità/Fortuna ed elenco personaggi con entrambi i numeri.
- `desktop/app/src/views/studio/scope.rs`: selettore modulare a due scelte affiancate per `Scope` («Tutti quelli del gioco» vs «Solo i miei») ed helper `scope_label`.
- `desktop/app/src/views/studio/lead.rs`: sezione Pezzo principale con tessera consigliato, alternative ordinate e galleria filtrabile.
- `desktop/app/src/views/studio/verdicts.rs`: plancia delle etichette sui pezzi liberi (con `scope::control` e anteprima `→ N` sulle fasce in bozza) e avviso pezzi da scartare sempre indossati nella panoramica.
- `desktop/app/src/views/studio/sheet.rs`: scheda editabile completa (con testata a due assi Qualità/Fortuna, comando primario «Builda e migliora» e 1° da sostituire) + panoramica quando nessun personaggio è aperto + contenitore scrollabile per `improve::page`.
- `desktop/app/src/views/studio/inspector.rs`: anteprima bozza, build proposta e pezzi indossati con qualità, fortuna, motivo `why`, `1° da sostituire` e «Migliora».
- `desktop/app/src/views/studio/farm.rs`: piano di farm a tutta larghezza.
- `desktop/app/src/views/studio/squads.rs`: vista tattica delle squadre consigliate e della copertura elementale.
- `desktop/app/src/views/studio/ranking.rs`: classifica completa dei pezzi a tutta larghezza con filtri, ordinamento a due versi, impaginazione `Pagination`, apertura personaggio e «Migliora».
