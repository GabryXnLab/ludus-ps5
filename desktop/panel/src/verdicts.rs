//! Le etichette dei pezzi liberi come andrebbero messe adesso, e perché alcuni restano senza.

use ludus_gear::choices::Scope;
use ludus_gear::labels::{Doubt, Label, Roster, Wanted, review};
use ludus_gear::{Choices, Gear, RoleGuide};

use crate::state::Game;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Verdicts {
    /// Bloccati, ed è giusto.
    pub keep: usize,
    pub lock: usize,
    pub discard: usize,
    /// (perché, quanti) di quelli che non si toccano, dal più frequente.
    pub leave: Vec<(String, usize)>,
    /// Chi indossa pezzi di una rarità che si scarta sempre: (id, nome, quanti).
    pub junk: Vec<(String, String, usize)>,
}

impl Verdicts {
    /// I pezzi liberi giudicati.
    pub fn total(&self) -> usize {
        self.keep + self.lock + self.discard + self.leave.iter().map(|l| l.1).sum::<usize>()
    }
}

impl Game {
    /// Per quali personaggi si giudica, con le scelte salvate.
    pub fn scope(&self) -> Scope {
        self.data.book.ready().map(|b| b.now.scope).unwrap_or_default()
    }

    /// I personaggi non posseduti che contano nelle etichette.
    pub(crate) fn others(&self) -> Vec<String> {
        let (Some(catalog), Some(inventory)) = (self.data.catalog.ready(), self.data.inventory.ready()) else { return Vec::new() };
        self.data.book.ready().map(|b| b.now.clone()).unwrap_or_default().others(catalog, inventory)
    }

    /// (posseduti, tutti quelli del gioco): quanti contano con ognuna delle due scelte.
    pub fn cast(&self) -> (usize, usize) {
        let owned = self.data.inventory.ready().map_or(0, |i| i.roles.len());
        let more = match (self.data.catalog.ready(), self.data.inventory.ready()) {
            (Some(catalog), Some(inventory)) => Choices::default().others(catalog, inventory).len(),
            _ => 0,
        };
        (owned, owned + more)
    }

    pub(crate) fn judge(&self) -> Verdicts {
        let Some(inventory) = self.data.inventory.ready() else { return Verdicts::default() };
        let profile = &self.data.profile;
        let more = self.data.more.ready().map_or(&[][..], Vec::as_slice);
        // Come chi mette le etichette, e come l'anteprima di una bozza: la seconda fonte conta con le scelte dell'utente sopra.
        let more: Vec<RoleGuide> = self.data.book.ready().map_or_else(|| more.to_vec(), |b| if more.is_empty() { Vec::new() } else { b.now.guides(more) });
        let others = self.others();
        let wanted = Wanted::new(profile, &[self.guides(), &more].concat(), inventory, &others);
        let roster = Roster::new(profile, self.guides(), inventory, &others);
        let mut out = Verdicts::default();
        for gear in inventory.gear.iter().filter(|g| g.equipped_by.is_none()) {
            let fresh = gear.level == 0;
            // Senza il blocco il verdetto manca comunque, e la simulazione su migliaia di pezzi costa secondi.
            let kept = self.keeps(gear);
            let label = if kept || gear.locked.is_none() {
                Label::Leave
            } else if fresh { wanted.fresh(profile, gear) } else { review(profile, &roster, gear, self.limits.min_chance).label };
            match label {
                Label::Keep => out.keep += 1,
                Label::Lock => out.lock += 1,
                Label::Discard => out.discard += 1,
                Label::Leave => {
                    let why = if kept { "Da tenere comunque: l'hai scelto tu".into() } else { self.why(&wanted, gear) };
                    match out.leave.iter_mut().find(|l| l.0 == why) {
                        Some(known) => known.1 += 1,
                        None => out.leave.push((why, 1)),
                    }
                }
            }
        }
        out.leave.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        for role in &inventory.roles {
            let worn = inventory.gear.iter().filter(|g| g.equipped_by.as_ref() == Some(&role.id) && profile.is_junk(g)).count();
            if worn > 0 {
                out.junk.push((role.id.clone(), role.name.clone(), worn));
            }
        }
        out
    }

    /// Perché un pezzo resta senza etichetta: il primo motivo che basta da solo.
    fn why(&self, wanted: &Wanted, gear: &Gear) -> String {
        if gear.locked.is_none() {
            return "Non si è letto se è bloccato".into();
        }
        if self.data.profile.rarity(gear.rarity).is_none() {
            return "Di questa rarità non si conoscono i valori".into();
        }
        match wanted.doubt(gear) {
            Some(Doubt::Roles) => "Manca un personaggio, o la guida di uno".into(),
            Some(Doubt::Sets(roles)) => {
                let names: Vec<String> = roles.iter().map(|r| self.role_name(r)).collect();
                format!("Le fonti non concordano sul set di {}", names.join(", "))
            }
            Some(Doubt::Slot) => "Una guida vuole il set e non dice con quale principale".into(),
            Some(Doubt::Floor) => "La principale può servire a una soglia che una guida non dà".into(),
            Some(Doubt::Lead(roles)) => {
                let names: Vec<String> = roles.iter().map(|r| self.role_name(r)).collect();
                format!("Non si sa quale pezzo principale serve a {}", names.join(", "))
            }
            Some(Doubt::Main(roles)) => {
                let names: Vec<String> = roles.iter().map(|r| self.role_name(r)).collect();
                format!("La guida non nomina la principale, ma può servire a {}", names.join(", "))
            }
            Some(Doubt::Imposed(roles)) => {
                let names: Vec<String> = roles.iter().map(|r| self.role_name(r)).collect();
                format!("Può essere il pezzo scelto a mano per {}, che non si trova più", names.join(", "))
            }
            None if !self.data.profile.labels.discard_is_label => "In questo gioco lo scarto distrugge: si decide a mano".into(),
            None => "Già potenziato: la guida del gioco da sola non basta a dire che è inutile".into(),
        }
    }
}
