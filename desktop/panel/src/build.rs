//! La build ideale di un personaggio come la mostra il dettaglio: solo una proposta, la finestra non equipaggia niente.

use ludus_gear::RoleGuide;

use crate::state::{Game, Panel, PieceRow};

#[derive(Clone, Debug, PartialEq)]
pub struct BuildView {
    /// Punteggio dell'equipaggiamento oggi e con la proposta, coi pezzi al livello massimo.
    pub now: f64,
    pub then: f64,
    /// I pezzi da mettere; il punteggio è quello medio a livello massimo.
    pub changes: Vec<PieceRow>,
    /// Quanti di quelli sono sotto il livello massimo.
    pub to_level: usize,
    /// Posti per cui non c'è nessun pezzo libero.
    pub missing: Vec<String>,
    /// Pezzi indossati e non letti: il punteggio di oggi vero è più alto.
    pub unread: usize,
    /// Il posto principale senza nessuno dei pezzi voluti. Assente = c'è, o la guida non dice quale serve.
    pub lead: Option<LeadGap>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LeadGap {
    /// Quelli che andrebbero bene, il consigliato per primo.
    pub wanted: Vec<String>,
    /// Quanti di questi si possiedono, in qualunque mano e con qualunque statistica.
    pub owned: usize,
    /// Quello che ci sta intanto, che vale poco perché è un altro pezzo.
    pub stopgap: Option<String>,
    /// Quanto vale un ripiego in quel posto, da 0 a 1.
    pub worth: f64,
    /// Ha pezzi indossati non letti: quello giusto può essere fra loro.
    pub unsure: bool,
}

impl LeadGap {
    pub fn text(&self) -> String {
        let names = self.wanted.join(" o ");
        let what = if self.unsure { format!("Forse manca il pezzo principale: {names}. Non tutto ciò che indossa è stato letto.") } else { format!("Manca il pezzo principale: {names}.") };
        let what = match self.owned {
            0 => what,
            1 => format!("{what} Ne hai uno, ma non entra in questa proposta."),
            n => format!("{what} Ne hai {n}, ma nessuno entra in questa proposta."),
        };
        match &self.stopgap {
            Some(name) => format!("{what} Intanto c'è {name}, un ripiego: in quel posto vale il {:.0} %.", self.worth * 100.0),
            None => what,
        }
    }
}

impl BuildView {
    pub fn summary(&self) -> String {
        let mut parts = vec![match self.changes.len() {
            0 => "Con i pezzi liberi non si migliora.".to_owned(),
            1 => "Un pezzo da cambiare".to_owned(),
            n => format!("{n} pezzi da cambiare"),
        }];
        if self.to_level > 0 {
            parts.push(format!("{} da potenziare, punteggio medio atteso", self.to_level));
        }
        if !self.missing.is_empty() {
            parts.push(format!("nessun pezzo libero per {}", self.missing.join(", ")));
        }
        if self.unread > 0 {
            parts.push(format!("{} indossati non letti: oggi vale di più", self.unread));
        }
        parts.join(" · ")
    }
}

impl Game {
    /// Assente = nessuna guida per lui, o il gioco non dice come si compone un equipaggiamento.
    fn build(&self, role: &str, mode: &str) -> Option<BuildView> {
        let proposal = self.proposals.iter().find(|p| p.role == role && p.mode == mode)?;
        let guide = self.guide(role, mode);
        let gear = &self.data.inventory.ready()?.gear;
        let changes: Vec<PieceRow> = proposal
            .picks
            .iter()
            .filter(|p| !p.kept)
            .filter_map(|p| Some(PieceRow { score: Some(p.score), ..self.piece(guide, gear.iter().find(|g| Some(&g.id) == p.gear.as_ref())?) }))
            .collect();
        let missing = proposal.picks.iter().filter(|p| p.gear.is_none()).map(|p| self.label(&p.slot)).collect();
        let to_level = changes.iter().filter(|p| p.max_level.is_some_and(|max| p.level < max)).count();
        let lead = guide.filter(|g| !g.leads.is_empty() && g.lead(&self.data.profile).is_some());
        let lead = lead.filter(|_| proposal.picks.iter().all(|p| p.lead != Some(true))).map(|g| LeadGap {
            wanted: self.plain_names(&g.leads),
            owned: gear.iter().filter(|p| g.lead(&self.data.profile) == Some(&p.slot) && g.leads.contains(&p.name)).count(),
            stopgap: proposal.picks.iter().find(|p| p.lead == Some(false)).and_then(|p| gear.iter().find(|g| Some(&g.id) == p.gear.as_ref())).map(|g| g.name.clone()),
            worth: self.data.profile.tuning.wrong_lead,
            unsure: proposal.unread > 0,
        });
        Some(BuildView { lead, now: proposal.now, then: proposal.then, changes, to_level, missing, unread: proposal.unread })
    }

    fn guide(&self, role: &str, mode: &str) -> Option<&RoleGuide> {
        self.guides().iter().find(|g| g.role == role && g.mode == mode)
    }

    /// I pezzi indossati, dal peggiore, coi voti di una modalità.
    fn worn_by(&self, role: &str, mode: &str) -> Vec<PieceRow> {
        let guide = self.guide(role, mode);
        let gear = self.data.inventory.ready().into_iter().flat_map(|i| &i.gear);
        let mut pieces: Vec<PieceRow> = gear.filter(|g| g.equipped_by.as_deref() == Some(role)).map(|g| self.piece(guide, g)).collect();
        pieces.sort_by(|a, b| a.score.unwrap_or(f64::MAX).total_cmp(&b.score.unwrap_or(f64::MAX)));
        pieces
    }
}

impl Panel {
    /// La build della modalità che si guarda; con una bozza già calcolata, quella di dopo.
    pub fn build(&self) -> Option<BuildView> {
        self.shown()?.build(&self.detail.as_ref()?.row.id, &self.edit.mode)
    }

    /// I pezzi che indossa il personaggio aperto, giudicati come [`Panel::build`].
    pub fn worn(&self) -> Vec<PieceRow> {
        let open = self.shown().zip(self.detail.as_ref());
        open.map(|(game, detail)| game.worn_by(&detail.row.id, &self.edit.mode)).unwrap_or_default()
    }

    fn shown(&self) -> Option<&Game> {
        self.edit.draft.as_ref().and_then(|d| d.game()).or(self.game.as_ref())
    }
}
