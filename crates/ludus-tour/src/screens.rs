//! `games/<gioco>/screens.json`: percorsi di tasti e zone, in pixel di `size`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// `[x, y, larghezza, altezza]`.
pub type Zone = [u32; 4];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Screens {
    pub size: [u32; 2],
    /// Dove ogni scheda scrive il suo nome.
    pub title: Zone,
    /// Dal gioco alla prima scheda del primo personaggio, e ritorno.
    pub enter: Vec<Press>,
    pub leave: Vec<Press>,
    /// Le schede nell'ordine del menu, col nome che scrivono in `title`.
    pub tabs: Vec<String>,
    pub next_tab: String,
    pub previous_tab: String,
    /// Dalla prima scheda di un personaggio alla prima del seguente.
    pub next_role: String,
    pub role_name: Place,
    #[serde(default)]
    pub weapon_name: Option<Place>,
    /// Le statistiche totali, una per riga.
    #[serde(default)]
    pub totals: Option<Place>,
    /// Percorso di crescita → dove se ne legge il livello.
    pub tracks: BTreeMap<String, Place>,
    pub gear: GearScreens,
    /// Il personaggio che porta il nome scelto dal giocatore.
    #[serde(default)]
    pub protagonist: Option<Protagonist>,
    /// La lista dei pezzi posseduti, coi filtri del gioco.
    #[serde(default)]
    pub stock: Option<StockScreens>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Protagonist {
    /// Il nome del giocatore, sulla schermata a cui porta il primo tasto di `enter`.
    pub player: Zone,
    /// Ciò che distingue le sue forme, nella prima scheda.
    pub form: Zone,
    /// Il nome nel catalogo, con `{}` al posto della forma.
    pub name: String,
}

/// Costo e set coi filtri, statistiche con l'ordinamento: i pezzi buoni finiscono in cima e se ne leggono pochi.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StockScreens {
    /// Quanti tasti di `gear.open` portano alla griglia; i seguenti, con `gear.close`, ne escono.
    pub enter: usize,
    pub next_page: String,
    /// Slot del profilo → dove la sua pagina, se aperta, è bianca.
    pub pages: BTreeMap<String, Zone>,
    pub set: SetMenu,
    pub sort: SortMenu,
    pub cells: Cells,
    /// Testi del pulsante quando il pannello mostra un pezzo.
    pub actions: Vec<String>,
    /// I tasti che mettono **e tolgono** blocco e scarto al pezzo sotto il cursore.
    pub lock: String,
    pub discard: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetMenu {
    /// Il filtro in corso, scritto a menu chiuso (troncato coi puntini): scegliere di nuovo lo stesso set lo toglierebbe.
    pub chosen: Zone,
    /// Lo stesso a menu aperto: comincia più a sinistra, e con più set spuntati li elenca con la virgola.
    pub chosen_open: Zone,
    /// Cosa dice la lista quando il filtro non trova nulla; lì il cursore non è più in griglia.
    pub empty: Sign,
    pub open: String,
    /// La prima voce, e cosa vi si legge: dice che il menu è aperto.
    pub first: Zone,
    pub first_text: String,
    /// Dove scorre il cursore, e i nomi accanto.
    pub cursor: Zone,
    pub names: Zone,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SortMenu {
    pub open: Vec<Press>,
    pub title: Zone,
    pub title_text: String,
    /// Dove scorre il cursore, dalla prima colonna all'ultima, e la zona dei testi della prima.
    pub cursor: Zone,
    pub names: Zone,
    /// Quanto dista una colonna dalla seguente.
    pub column: u32,
    pub reset: String,
    pub confirm: String,
    /// Dove torna il cursore dopo la conferma, e il tasto che lo riporta in griglia.
    pub done: Zone,
    pub back: String,
    pub main: BTreeMap<String, String>,
    pub sub: BTreeMap<String, String>,
    /// Quanti attributi ammette il gioco.
    pub max: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cells {
    /// Il cursore sulla prima cella, e di quanto si sposta.
    pub first: Zone,
    /// Lo stesso sulla prima cella dell'ultima riga, quando la lista ne ha più di `rows`: è allineata al fondo.
    pub last: Zone,
    pub step: [u32; 2],
    /// Dove una cella scrive quanti pezzi uguali contiene, da `first`: [dx, dy, larghezza, altezza]. I pezzi potenziati
    /// lì scrivono «+livello».
    pub pile: Zone,
    pub columns: u32,
    /// Le righe che si vedono intere: più in basso è la lista a scorrere, e il cursore resta sull'ultima di queste.
    pub rows: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Press {
    pub button: String,
    /// Cosa si aspetta chi preme: ludusd lo chiede per ✕ e lo scrive nel registro.
    pub expect: String,
    /// La scheda che deve comparire. Assente = nessun titolo da aspettare.
    #[serde(default)]
    pub until: Option<String>,
    /// Dove deve comparire il cursore. Assente = non si controlla.
    #[serde(default)]
    pub cursor: Option<Zone>,
    /// Testo che c'è solo a schermata aperta, per quando il cursore può comparire ovunque.
    #[serde(default)]
    pub shows: Option<Sign>,
    /// Da dove si preme: titolo e cursore visti subito prima, a ogni pressione. Dove ✕ ha effetti è obbligatorio.
    #[serde(default)]
    pub from: Option<From>,
    /// Cosa si deve leggere prima di premere. Obbligatorio per OPT in `enter`: fuori dal mondo fa altro.
    #[serde(default)]
    pub needs: Option<Sign>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sign {
    pub zone: Zone,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct From {
    pub title: String,
    pub cursor: Zone,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    pub tab: String,
    pub zone: Zone,
}

/// Il dettaglio dei pezzi indossati, uno slot per volta.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GearScreens {
    pub tab: String,
    pub open: Vec<Press>,
    pub close: Vec<Press>,
    /// Il cursore accanto a ogni slot, nell'ordine in cui `next` li scorre.
    pub slots: Vec<Zone>,
    /// Il centro del «+» che ogni slot mostra da vuoto, nello stesso ordine: si vedono tutti insieme, senza passarci.
    #[serde(default)]
    pub plus: Vec<[u32; 2]>,
    pub next: String,
    pub head: Zone,
    pub main: Zone,
    pub subs: Zone,
    /// Il testo che segue l'ultima secondaria: da lì in giù la zona contiene altro.
    pub subs_end: String,
    /// Righe della zona che non sono statistiche e non stanno al posto di nessuna secondaria.
    #[serde(default)]
    pub subs_ignore: Vec<String>,
    /// Righe che stanno al posto di una secondaria prevista dal livello ma non ancora uscita.
    #[serde(default)]
    pub subs_pending: Vec<String>,
    /// Zona e segno delle righe col nome del set («Nome (2/5)»): si legge solo quando il nome del pezzo non basta.
    pub set: Zone,
    pub set_mark: String,
    /// Zona del pulsante e testo che ha solo quando lo slot contiene il pezzo mostrato: su uno slot vuoto il
    /// pannello resta quello di un altro pezzo.
    pub action: Zone,
    pub worn: String,
    /// Zona e testo prima del nome di chi indossa il pezzo.
    pub owner: Zone,
    pub owner_mark: String,
    /// Somma dei costi scritta dal gioco («12/12»): deve tornare con gli slot letti.
    #[serde(default)]
    pub total: Option<Total>,
    /// La rarità dal colore di una scritta.
    #[serde(default)]
    pub rarity: Option<RarityColor>,
    /// Le icone di blocco e scarto, lette dalla luce.
    pub locked: Lamp,
    pub discarded: Lamp,
}

/// Un'icona a due stati: luce media (0-255) della zona in ciascuno. Fuori da entrambi gli intervalli l'icona non c'è
/// o sta cambiando, e non si conclude nulla.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lamp {
    pub zone: Zone,
    pub on: [f64; 2],
    pub off: [f64; 2],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Total {
    pub zone: Zone,
    /// Lo stesso totale fuori dal dettaglio, dove nessun pezzo evidenziato lo cambia: vale quando gli slot sono tutti vuoti.
    pub closed: Zone,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RarityColor {
    pub zone: Zone,
    /// Rarità → tinta in gradi (0-360) dei pixel più saturi della zona.
    pub hues: BTreeMap<u8, f32>,
}

/// La zona dove si cerca un «+»: bracci e diagonali più lo scarto ammesso.
pub(crate) fn around_plus([x, y]: [u32; 2]) -> Zone {
    [x.saturating_sub(13), y.saturating_sub(12), 27, 25]
}

impl Cells {
    /// La zona del numero nella cella il cui cursore sta in `cell`.
    pub(crate) fn pile_at(&self, cell: Zone) -> Zone {
        [cell[0] + self.pile[0], cell[1] + self.pile[1], self.pile[2], self.pile[3]]
    }
}

impl GearScreens {
    /// La zona che contiene tutti i «+»: un fotogramma solo per tutti gli slot.
    pub(crate) fn column(&self) -> Option<Zone> {
        self.plus.iter().map(|p| around_plus(*p)).reduce(|[ax, ay, aw, ah], [bx, by, bw, bh]| {
            let (x, y) = (ax.min(bx), ay.min(by));
            [x, y, (ax + aw).max(bx + bw) - x, (ay + ah).max(by + bh) - y]
        })
    }
}

impl Screens {
    pub fn parse(json: &str) -> Result<Self, String> {
        let s: Self = serde_json::from_str(json).map_err(|e| format!("schermate illeggibili: {e}"))?;
        let errors = s.validate();
        if errors.is_empty() { Ok(s) } else { Err(errors.join("\n")) }
    }

    /// Tutti gli errori insieme: chi scrive il file (un agente) li corregge in un giro solo.
    pub fn validate(&self) -> Vec<String> {
        let mut errors = Vec::new();
        let g = &self.gear;
        let places = [Some(&self.role_name), self.weapon_name.as_ref(), self.totals.as_ref()].into_iter().flatten().chain(self.tracks.values());
        let mut zones: Vec<Zone> = vec![self.title, g.head, g.main, g.subs, g.set, g.action, g.owner, g.locked.zone, g.discarded.zone];
        zones.extend(g.total.iter().flat_map(|t| [t.zone, t.closed]).chain(g.rarity.iter().map(|r| r.zone)));
        zones.extend(g.slots.iter().chain(g.open.iter().chain(&g.close).chain(&self.enter).chain(&self.leave).filter_map(|p| p.cursor.as_ref())));
        if !g.plus.is_empty() && g.plus.len() != g.slots.len() {
            errors.push("gear.plus: uno per slot, o nessuno".into());
        }
        zones.extend(g.column());
        for step in g.open.iter().chain(&g.close) {
            zones.extend(step.shows.iter().map(|s| s.zone).chain(step.from.iter().map(|f| f.cursor)));
            // Un ✕ di troppo qui equipaggia o rimuove un pezzo.
            if step.button == "X" && step.from.is_none() {
                errors.push(format!("gear: ✕ («{}») senza `from`", step.expect));
            }
        }
        zones.extend(self.enter.iter().filter_map(|p| p.needs.as_ref()).map(|s| s.zone));
        if self.enter.iter().any(|p| p.button == "OPT" && p.needs.is_none()) {
            errors.push("enter: OPT senza `needs`: in un'altra schermata non apre il menu".into());
        }
        if let Some(p) = &self.protagonist {
            zones.extend([p.player, p.form]);
        }
        if let Some(s) = &self.stock {
            let c = &s.cells;
            let last = [c.first[0] + c.step[0] * c.columns.saturating_sub(1), c.first[1] + c.step[1] * c.rows.saturating_sub(1), c.first[2], c.first[3]];
            zones.extend([s.set.first, s.set.chosen, s.set.empty.zone, s.set.cursor, s.set.names, s.sort.title, s.sort.cursor, s.sort.names, s.sort.done, c.first, last, c.pile_at(last)]);
            zones.extend(s.pages.values().chain(s.sort.open.iter().filter_map(|p| p.cursor.as_ref())));
            if s.lock == "X" || s.discard == "X" {
                errors.push("stock: in griglia ✕ equipaggia, non può mettere etichette".into());
            }
            if s.enter == 0 || s.enter > g.open.len() || s.sort.column == 0 || s.cells.columns == 0 {
                errors.push("stock: `enter` conta i tasti di gear.open, e le colonne sono almeno una".into());
            }
        }
        for place in places {
            zones.push(place.zone);
            if !self.tabs.contains(&place.tab) {
                errors.push(format!("scheda ignota «{}»", place.tab));
            }
        }
        if !self.tabs.contains(&g.tab) {
            errors.push(format!("gear: scheda ignota «{}»", g.tab));
        }
        if self.tabs.first() != Some(&self.role_name.tab) {
            errors.push("role_name deve stare nella prima scheda: è lì che si sa chi si sta leggendo".into());
        }
        for lamp in [&g.locked, &g.discarded] {
            if lamp.on[0] <= lamp.off[1] && lamp.off[0] <= lamp.on[1] {
                errors.push(format!("icona {:?}: gli intervalli acceso e spento si toccano", lamp.zone));
            }
        }
        for [x, y, w, h] in zones {
            if w == 0 || h == 0 || x + w > self.size[0] || y + h > self.size[1] {
                errors.push(format!("zona [{x}, {y}, {w}, {h}] fuori da {}×{}", self.size[0], self.size[1]));
            }
        }
        errors
    }
}
