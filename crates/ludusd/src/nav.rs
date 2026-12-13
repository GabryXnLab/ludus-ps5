//! Dopo `up` lo stream arriva sul gioco o sul centro di controllo (dal riposo la PS5 riprende da dove
//! era): da lì si va alla home con il pad guardando le schermate. Percorso provato a mano su ludus-pc
//! (2026-10-31 00:38-00:40, MISURE §F1.9): PS breve apre il centro, `DN` porta il fuoco sull'icona Home,
//! `X` la apre; PS tenuto ≥ 800 ms lo blocca la sicurezza del pad. Dal vivo con `up` (2026-10-31 08:46,
//! MISURE §F1.11): `DN; X` sul centro arriva alla home ma col riquadro del gioco a fuoco (`ps5.hub_gioco`);
//! `ps5.home` è la stessa home col fuoco su «Benvenuto», a sinistra dei giochi. Premere PS da lì riapriva il
//! centro sopra le schede, preso per la libreria, in un giro senza fine.

pub const HOME: &str = "ps5.home";
const CENTER: &str = "ps5.centro_controllo";
const HUB: &str = "ps5.hub_gioco";
/// Etichetta da dare ai frame della selezione utente quando entreranno in fixtures/frames (compare solo
/// con la PS5 spenta del tutto, F1.10).
pub const USER_SELECT: &str = "ps5.selezione_utente";

/// Apre il centro di controllo da qualunque schermata della console o del gioco.
pub const OPEN_CENTER: &str = "PS:100";
/// Dal centro appena aperto: fuoco sulla barra (icona Home) e conferma; il ritardo lascia finire
/// l'animazione del fuoco prima di `X`. Mai `LT` sulla barra: da Home ricomincia da destra, sull'icona di
/// accensione, e `X` apre il menu energia (provato il 2026-10-31 08:51: la PS5 è andata a riposo).
pub const CENTER_TO_HOME: &str = "[DN:100; +600 X:100]";
/// Dalla home con un gioco a fuoco: un riquadro a sinistra per volta fino a «Benvenuto».
pub const HUB_LEFT: &str = "LT:100";
/// Dalla selezione utente: il profilo a fuoco è l'ultimo usato e l'utente non ha PIN (proprietario,
/// 2026-10-30), quindi basta confermarlo; la PS5 porta poi alla home da sola.
pub const PICK_USER: &str = "X:100";
/// Chiude il centro: dopo un tentativo fallito il fuoco non è più quello d'apertura.
pub const CLOSE_CENTER: &str = "O:100";

/// Prossima azione per arrivare alla home. `None`: arrivati (`screen` è la home) oppure da aspettare
/// (schermata ignota o vista di chiaki-ng). `last` è l'ultima azione mandata da questa navigazione.
pub fn next_step(screen: Option<&str>, last: Option<&str>) -> Option<&'static str> {
    match screen? {
        HOME => None,
        s if s.starts_with("chiaki.") => None,
        USER_SELECT if last == Some(PICK_USER) => None,
        USER_SELECT => Some(PICK_USER),
        CENTER if last == Some(CENTER_TO_HOME) => Some(CLOSE_CENTER),
        CENTER => Some(CENTER_TO_HOME),
        HUB => Some(HUB_LEFT),
        _ => Some(OPEN_CENTER),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ludus_proto::lan;

    #[test]
    fn steps_parse_as_lan() {
        for s in [OPEN_CENTER, CENTER_TO_HOME, CLOSE_CENTER, PICK_USER, HUB_LEFT] {
            lan::parse(s).unwrap();
        }
    }

    #[test]
    fn game_center_home() {
        assert_eq!(next_step(Some("game.hsr"), None), Some(OPEN_CENTER));
        assert_eq!(next_step(Some(CENTER), Some(OPEN_CENTER)), Some(CENTER_TO_HOME));
        assert_eq!(next_step(Some(CENTER), None), Some(CENTER_TO_HOME));
        assert_eq!(next_step(Some(HOME), Some(CENTER_TO_HOME)), None);
    }

    #[test]
    fn hub_walks_left_to_home() {
        // PS sulla home apre il centro sopra le schede, che si confondeva con la libreria e ripremeva PS.
        assert_eq!(next_step(Some(HUB), Some(CENTER_TO_HOME)), Some(HUB_LEFT));
        assert_eq!(next_step(Some(HUB), Some(HUB_LEFT)), Some(HUB_LEFT));
        assert_eq!(next_step(Some(HOME), Some(HUB_LEFT)), None);
    }

    #[test]
    fn waits_on_unknown_and_chiaki() {
        assert_eq!(next_step(None, None), None);
        assert_eq!(next_step(Some("chiaki.connecting"), None), None);
    }

    #[test]
    fn failed_center_closes_and_reopens() {
        assert_eq!(next_step(Some(CENTER), Some(CENTER_TO_HOME)), Some(CLOSE_CENTER));
        assert_eq!(next_step(Some("game.hsr"), Some(CLOSE_CENTER)), Some(OPEN_CENTER));
    }

    #[test]
    fn user_select_confirms_once() {
        assert_eq!(next_step(Some(USER_SELECT), None), Some(PICK_USER));
        // Il login richiede qualche secondo: un secondo X sulla stessa schermata aprirebbe altro.
        assert_eq!(next_step(Some(USER_SELECT), Some(PICK_USER)), None);
        assert_eq!(next_step(Some(HOME), Some(PICK_USER)), None);
    }
}
