# O26, parte dati: impostazioni dal catalogo e limiti tutti visibili

Base `fad5162` (O34). Nuovi: `desktop/panel/src/{settings,limits}.rs`. Catalogo da 12 a 16 voci: `battle.energy`, `limits.levelings`, `limits.day_budget` (schermata), `limits.day_levelings`; `unlimited` sta con `limits.budget`.
Per IMPOSTAZIONI.md, in più: con `limits.json` illeggibile non si parte (prima si partiva coi limiti iniziali).
## Esiti
- `desktop/`, `cargo test --locked --no-fail-fast`: 82 → 105 verdi, 0 rossi. Workspace: 854 → 854, 0 rossi, 9 ignorati. Clippy in `desktop/`: nessun avviso nuovo; con `-D warnings` è rosso già in base. `ludus-settings` pulito con `-D warnings`.
- `impostazioni.py`, `test_settings_coverage.py` (11) e guardia pubblica: verdi.
- Una prova cambiata: `a_resource_without_a_cap_is_still_shown…` voleva `purses` vuoto, ora vuole la riga `Unlimited` con la spesa (punto 5). `Offer.unlimited` tolto: diceva la stessa cosa.
## Mutazioni (ognuna rossa)
| Regola rotta | Prova rossa (una) |
|---|---|
| righe solo per chi ha un tetto | `every_resource_an_upgrade_costs_has_a_row_in_the_real_games` |
| assenza = senza limite; lo stesso al giorno | `a_cap_no_limit_and_undeclared_are_three_different_states`; `the_day_has_the_same_three_states` |
| svuotare non scrive `unlimited` / non toglie `budget`; un numero non toglie `unlimited` | `emptying_a_row_moves_it_to_unlimited_and_a_number_brings_it_back` (tutte e tre) |
| conversione di un pezzo solo; id al posto dei nomi | `levelings_are_translated_with_the_names_of_the_game` |
| avvio senza limiti; coi limiti illeggibili | `without_any_limit_the_start_is_off_and_says_why`; `unreadable_limits_stop_the_start` |
| `Used` solo coi tetti; `Purse` non dichiarata taciuta | `the_story_lists_what_has_no_cap`; `an_undeclared_resource_is_shown_and_not_spent` |
## Per la grafica (`write` = `|w| if demo { Ok(()) } else { paths.save_settings(w) }`)
- All'avvio: `panel.settings = Some(paths.load_settings(None))`. Finché manca, le voci di tutto Ludus dicono «non ancora lette».
- `Page { simple, advanced }`: `let page = panel.settings_page(&ludus_settings::catalog());` · `page.search("energia")` → righe, anche avanzate.
- `Row { setting, start, now, broken, note }`: `row.text(&row.now.value)` → «nessun limite» · `row.when()` · `row.opens()` → `Some("limiti")` · `row.setting.source`. `broken` = file illeggibile.
- `panel.set_setting(&row.setting, json!(240), write)` · `panel.reset_setting(&row.setting, write)`. Falso = il perché è in `panel.notice`. Le voci `Place::Choices` aprono la bozza di sempre: poi `job`, `computed`, `save`.
- `CapRow { id, name, cap, day, top }`: `game.caps()`. `Cap::{Max(n), Unlimited, Undeclared}`: `row.cap.text()`, `row.cap.max()`.
- `panel.edit_limits(|l| set_cap(l, &row.id, None), write)` (vuoto = nessun limite) · `set_day_cap(l, &row.id, Some(50))` · `game.levelings_note(3.0)`, già in `row.note` · `grouped(427800)` → «427.800».
- `Purse.cap` e `Used.cap` ora sono `Cap`; `Purse` ha anche le non dichiarate che fermano un pezzo.
- In `app` ho adattato solo i tipi. Testi toccati: `confirm.rs` «(senza tetto, …)», `run.rs` «30 / senza tetto». `need_text` è uguale. `purse_row` e `views/limits.rs` mostrano ancora solo i tetti: le altre righe vanno disegnate.
- `cap_slider` scrive in `budget` senza `set_cap`: va bene finché si mostra solo a chi ha un tetto.
## Limiti e non verificato
- Il giorno non ha un suo `unlimited`: vuoto è «nessun limite» solo se la risorsa è dichiarata per l'ordine, altrimenti resta «non dichiarata».
- `Order.lift` vuole un numero per ogni risorsa. Il pannello non ne crea: lo fa solo `single.rs`, coi suoi tetti. Chi lo avvierà da qui deve rifiutare se `cap.max()` è `None`.
- `Files::choices` di `ludus-tour` non è pubblica: è provato che il `choices.json` scritto, letto con `Book::load` come fa lui, dà 240. Nessun programma legge ancora `settings.json`.
- Non verificato: la finestra a schermo (`cargo run -p ludus-desktop` in `desktop/`, con un display), aarch64, `scripts/agent/verify.sh --full`.
## Domande
- L'energia si vede in ogni gioco ma vale solo dove Ludus combatte (Star Rail). (a) Lasciarla, lo dice la spiegazione: consigliata. (b) Un campo `games` nel catalogo.

FINITO
