# DESIGN.md — Linguaggio visivo di Ludus (Desktop)

Questo documento definisce il linguaggio visivo e d'interazione di `ludus-desktop`, costruito interamente sui token e sulle primitive di **Kosmos** (`presets::athena()`, chiaro e scuro). Un altro agente (Claude) che corregge difetti o rifinisce schermate riusa questi pattern e token senza introdurre stili paralleli.

## 1. Principi visivi

- **Strumento da esperto, non vetrina generica**: l'utente conosce bene i propri giochi e usa la vista grande su monitor ampio (1440×900, 1920×1080) per ispezionare, modificare e confrontare prima di confermare. Ogni pixel lavora per chiarezza, densità leggibile e orientamento immediato.
- **Ogni vista ha la forma dei suoi dati**: niente blocchi identici ripetuti ovunque.
  - **Roster personaggi** (colonna sinistra): voce fissa «Panoramica» in cima (selezionata quando nessun personaggio è aperto, per tornare in un clic alle etichette globali), seguita dall'elenco compatto e filtrabile per 60+ voci con volto, elemento, punteggio e segnale di personalizzazione.
  - **Scheda personaggio** (colonna centrale): sezioni visivamente distinte in base alla semantica:
    - *Testata*: identità del personaggio + `ProgressRing` complessivo + `StatRow` (crescita / equipaggiamento) + azioni di ripristino.
    - *Barra modalità*: selettore di profili (`ModeTab`) con stato «In uso», rinomina inline, aggiunta/rimozione immediata e (quando ci sono più modalità) provenienza della scelta (`Chosen`: utente con comando «Ridai alle squadre», squadra `#N` con compagni e rimando alla vista Squadre, oppure nessuna squadra).
    - *Pezzo principale* (`studio/lead.rs`, solo dove il profilo lo prevede): tessera dedicata per il consigliato (`1° · Consigliato`) con immagine e possesso, righe ordinate per le alternative, badge «2 posti · secondo libero» se `doubled`, `Callout::warning` con la conseguenza sugli scarti quando nessuno è voluto, e galleria filtrabile a 2 colonne per le 35–45 alternative (salvataggio via `Panel::set_leads`, reset via `GearField::Leads`).
    - *Set voluti*: fila prioritaria numerata (`1°`, `2°`…) con riordino ↑/↓ e picker espandibile per gli altri set.
    - *Principali per posto*: `Grid` modulare adattiva a 2-3 colonne (una mini-card per slot), con scelte ordinate sopra e cluster di aggiunta rapida sotto.
    - *Pesi secondarie*: banco di fader `ControlledSlider` (rilascio differito), ordinato per peso calcolato così nessuna riga salta durante la regolazione; pesi a 0 attenuati in `fg3`.
    - *Armi / Coni*: lista prioritaria con badge di possesso (`×N` / `0` / `—`) e picker ricercabile per cataloghi fino a ~30 voci.
    - *Soglie*: misuratori di obiettivo con `NumberInput` + barra di raggiungimento rispetto alla build proposta (`Ok` / `Warn` / motivo in chiaro).
  - **Ispettore vivo** (colonna destra): visibile accanto a un personaggio aperto e anche nella panoramica appena nasce una bozza (es. cambio della scelta etichette): *Anteprima bozza* in cima quando attiva (con `CardAura::Accent`, conteggi dei pezzi che passano a «da bloccare» / «da scartare» / «senza verdetto», eventuale avviso etichette non lette, build che cambiano e comandi Salva/Scarta); quando nessun personaggio è aperto e cambia `Scope`, scheda contestuale *Regola etichette in bozza*; con personaggio aperto, *Build proposta* (Oggi → Proposta, `Callout::warning` se manca il pezzo principale `BuildView::lead`, e pezzi da cambiare) e *Pezzi indossati* collassabili con `Callout::error` riassuntivo e pillola `Rarità da scartare` (`Tone::Err`) sui pezzi `PieceRow::junk`.
  - **Piano di farm** (`studio_tab == 1`): vista a tutta larghezza pensata per il gioco intero, senza colonna personaggi: KPI di sintesi (`Grid` a 3 colonne), *Hero Card* per il dominio «Da fare per primo» (`next == true`), griglia a 2 colonne per gli altri domini con barra di priorità, set, personaggi beneficiari cliccabili e squadra ordinata (o avviso chiaro se manca).
  - **Squadre** (`studio_tab == 2`): lavagna tattica a tutta larghezza (forma distinta dal farm):
    - *Plancia di copertura elementale*: riepilogo (numero squadre, elementi coperti su totale, forza massima), elementi coperti col numero di squadra (`#1`, `#2`…) e `Callout::warning` per gli elementi scoperti (`uncovered`).
    - *Avviso bozza*: se c'è una bozza aperta, `Callout::info` esplicito perché le squadre mostrate riflettono ancora le scelte salvate.
    - *Squadra #1* (`CardAura::Accent`): intestazione con trofeo, elementi colpiti (`hits`) con icone in linea e forza ad anello (`ProgressRing::label(false)`), seguita dalle tessere membro affiancate in riga uniforme (`Row` con `Items::Stretch`, stessa altezza).
    - *Squadre #2..#N* (fasce a tutta larghezza): distinguono subito gli elementi nuovi aggiunti (`adds`, in `Tone::Accent`) da quelli già coperti (`hits` residui, `Tone::Neutral`), forza e tessere membro.
    - *Tessere membro* (`Level::Raised`, cliccabili → aprono la scheda del personaggio in `studio_tab = 0`): ritratto, nome completo **mai troncato**, forza (stesse soglie 0–100), ruoli (`does`), modalità se non principale (o se scelta a mano `by_hand`) e sostituzione (`instead_of`, col ritratto e nome completo). Fonte (`source`) in `Ink::Fg3` in fondo alla fascia.
  - **Nessun personaggio aperto**: panoramica operativa del gioco: KPI, eventuale `Callout::error` per i personaggi che indossano pezzi di rarità da scartare (`Verdicts::junk`, cliccabili per aprire la scheda), plancia delle etichette sui pezzi liberi (`Game::verdicts`) con il selettore modulare a due scelte affiancate (`views/studio/scope.rs`: «Tutti quelli del gioco» vs «Solo i miei», con numero di personaggi, barra di copertura, spiegazione che build/squadre/punteggi restano sui posseduti, stato salvato/bozza, reset singolo e `Callout::error` se `Game::book()` è illeggibile), ripartizione a 4 fasce (con freccia `→ N` in bozza sui totali che cambiano) e motivi completi per i pezzi senza verdetto, personaggi prioritari cliccabili e accesso diretto al farm.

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

### Punteggi e stati
- **Punteggio 0–100** (`views::score_pill`): `< 40` → `Tone::Err`, `40..70` → `Tone::Warn`, `≥ 70` → `Tone::Ok`, `None` → `Tone::Unknown` («—»).
- **Valori non letti / ignoti**: sempre `«—»` in `Ink::Fg3` o `Tone::Unknown`, mai `0`.
- **Anteprima bozza (`Preview`)**:
  - `lock` → `Tone::Ok` (se > 0), `discard` → `Tone::Warn` (se > 0), `leave` → `Tone::Unknown` (se > 0).
  - `EffectView::note` è sempre mostrata in `Callout::warning` prima dei cambiamenti, così «0 cambiamenti» non è mai fuorviante.
  - Variazioni build (`before → after`): miglioramento `Tone::Ok`, peggioramento `Tone::Err`, invariato `Tone::Neutral`.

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
  - Barra superiore fissa con selettore gioco, tab (`Personaggi` / `Piano di farm` / `Squadre`), storia (`Annulla`/`Ripeti`), ripristino globale e `ThemeToggle`.
  - Colonna sinistra (Roster): `Extent::Units(74)` (296 px).
  - Colonna centrale (Scheda): `.grow().no_min_w()` (~704 px a 1440 px; ~1184 px a 1920 px).
  - Colonna destra (Ispettore): `Extent::Units(98)` (392 px).
  - Breakpoint di contenitore tramite `Grid` 12 colonne: a 1440 px le principali stanno in 2 colonne e i pesi in 1 colonna ampia; a 1920 px le principali passano a 3 colonne e i pesi a 2 colonne.

## 4. Interazione, conferme e prestazioni

- **Calcoli fuori dal filo UI**: ogni mutazione passa da `shell.edit(|p| …, cx)` che lancia `Panel::job` sul background executor.
- **Cursori al rilascio**: i `ControlledSlider` dei pesi secondari aggiornano solo `StudioState::dragging_weights` durante `on_change` per feedback immediato; la bozza viene aggiornata solo in `on_release`.
- **Conferme distruttive**: «Ripristina personaggio» (`reset_role`) e «Ripristina tutto» (`reset_all`) chiedono conferma esplicita con `overlays::open_confirm` e `Confirm::danger()`, spiegando cosa viene riportato al principio.
- **Accessibilità & movimento**: contrasto garantito dai token Kosmos (chiaro e scuro), label accessibili su tutti gli `IconButton`, `ControlledSlider`, `NumberInput` e `Field`; animazioni affidate ai soli componenti Kosmos (`ProgressBar::id`, `Collapsible`, `Spinner`), che rispettano automaticamente `Motion` e movimento ridotto.

- **Finestre**: si aprono con `gpui_kit::open_window`, mai `cx.open_window`: senza lo stato dei componenti la prima conferma chiude il programma.

## 5. Dove vivono componenti e helper riusabili

- `desktop/app/src/views/mod.rs`: `thumb`, `tagged`, `tagged_line`, `score_pill`, `tone` (condivisi tra colonna e vista grande).
- `desktop/app/src/views/studio/mod.rs`: barra superiore, `origin_pill`, `was_note`, `reset_field_button`, `confirm_reset_role`, `confirm_reset_all`.
- `desktop/app/src/views/role.rs`: il personaggio nella colonna da 480. Sola lettura più il cambio di modalità; riusa pillole, modalità e anteprima della vista grande.
  Un elenco solo, un'origine nel titolo; accanto alla riga solo se è diversa.
- `desktop/app/src/views/studio/roster.rs`: voce «Panoramica» ed elenco filtrabile dei personaggi.
- `desktop/app/src/views/studio/scope.rs`: selettore modulare a due scelte affiancate per `Scope` («Tutti quelli del gioco» vs «Solo i miei») ed helper `scope_label`.
- `desktop/app/src/views/studio/lead.rs`: sezione Pezzo principale con tessera consigliato, alternative ordinate e galleria filtrabile.
- `desktop/app/src/views/studio/verdicts.rs`: plancia delle etichette sui pezzi liberi (con `scope::control` e anteprima `→ N` sulle fasce in bozza) e avviso pezzi da scartare sempre indossati nella panoramica.
- `desktop/app/src/views/studio/sheet.rs`: scheda editabile completa + panoramica quando nessun personaggio è aperto.
- `desktop/app/src/views/studio/inspector.rs`: anteprima bozza, build proposta, pezzi indossati.
- `desktop/app/src/views/studio/farm.rs`: piano di farm a tutta larghezza.
- `desktop/app/src/views/studio/squads.rs`: vista tattica delle squadre consigliate e della copertura elementale.
