//! Conferme obbligatorie per azioni irreversibili o delicate di «Builda e migliora».

use kosmos::prelude::*;
use ludus_panel::Command;
use ludus_panel::improve::{Close, Offer, Purse, Story};

use crate::shell::Shell;

/// Conferma prima di partire davvero nel gioco: mostra personaggio, massimo spendibile per risorsa
/// e spiega chiaramente cosa non torna indietro.
pub(super) fn start_real(
    role_name: String,
    offer: &Offer,
    command: Command,
    shell: Entity<Shell>,
    window: &mut Window,
    cx: &mut App,
) {
    let mut consequences: Vec<String> = offer.purses.iter().filter_map(Purse::line).collect();
    if offer.purses.iter().all(|p| p.most == 0) {
        consequences.insert(0, "Nessuna risorsa da spendere: Ludus farà solo scambi con pezzi già pronti.".to_owned());
    }

    if offer.fit > 0 {
        let word = if offer.fit == 1 { "1 pezzo".to_owned() } else { format!("{} pezzi", offer.fit) };
        consequences.push(format!("Proverà al massimo {word}, fermandosi al primo limite raggiunto."));
    }

    if !offer.takes.is_empty() {
        let count = offer.takes.len();
        let word = if count == 1 { "1 pezzo".to_owned() } else { format!("{count} pezzi") };
        consequences.push(format!("Sposterà {word} presi da altri personaggi non protetti."));
    }

    consequences.push("Le risorse spese nel gioco non tornano indietro. Puoi fermare Ludus in ogni momento dopo il passo in corso.".to_owned());

    let spec = overlays::Confirm::new(format!("Potenziare {role_name} nel gioco?"))
        .detail("Ludus entrerà nel gioco vero, potenzierà i pezzi più promettenti ed equipaggerà i migliori entro i tuoi limiti.")
        .consequences(consequences)
        .confirm_label("Sì, parti davvero")
        .cancel_label("Annulla")
        .danger();

    overlays::open_confirm(window, cx, spec, move |_, cx| {
        shell.update(cx, |s, cx| s.send(command.clone(), cx));
    });
}

/// Conferma prima di chiudere un lavoro rimasto a metà o con un dubbio: invita esplicitamente
/// a guardare prima il gioco sullo schermo.
pub(super) fn close_unfinished(
    story: &Story,
    command: Command,
    shell: Entity<Shell>,
    window: &mut Window,
    cx: &mut App,
) {
    let mut consequences = vec![
        "Guarda prima il gioco sullo schermo per verificare quali pezzi sono stati potenziati o equipaggiati.".to_owned(),
    ];

    if matches!(story.end.as_ref().map(|(c, _)| *c), Some(Close::Doubt)) {
        consequences.push("C'è un passaggio con esito incerto: chiudendo ora, Ludus non lo controllerà più.".to_owned());
    }

    if !story.left.is_empty() {
        let word = if story.left.len() == 1 {
            "Resta 1 pezzo da equipaggiare che non verrà più spostato da solo.".to_owned()
        } else {
            format!("Restano {} pezzi da equipaggiare che non verranno più spostati da soli.", story.left.len())
        };
        consequences.push(word);
    }

    consequences.push("Il resoconto verrà archiviato e potrai preparare un nuovo giro.".to_owned());

    let spec = overlays::Confirm::new(format!("Chiudere il lavoro su {}?", story.role_name))
        .detail("Questo lavoro non è arrivato fino in fondo. Se vuoi continuare da dove si era fermato, scegli «Riprendi».")
        .consequences(consequences)
        .confirm_label("Ho guardato il gioco, chiudi")
        .cancel_label("Torna indietro")
        .danger();

    overlays::open_confirm(window, cx, spec, move |_, cx| {
        shell.update(cx, |s, cx| s.send(command.clone(), cx));
    });
}
