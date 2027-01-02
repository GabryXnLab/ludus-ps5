//! «Builda e migliora»: la proposta per un personaggio prima di spendere, l'ordine che parte dal comando dell'utente e il suo racconto,
//! mentre va e alla fine. I conti stanno in [`ludus_gear::improve`]; qui c'è ciò che si legge.

use std::collections::BTreeSet;

use ludus_gear::cost::Cost;
use ludus_gear::improve::{Judge, Move, Others, Plan, Take, Try, unread};
use ludus_gear::lift::worst;
use ludus_gear::limits::{Bill, NO_LIMIT};
use ludus_gear::raise::{Act, End, Journal};
use ludus_gear::upgrade::Limits;
use ludus_gear::{Catalog, Gear, GameProfile, Inventory, RoleGuide, score};
use ludus_tour::{Start, unsettled};

use crate::command::Command;
use crate::data::Loaded;
use crate::limits::{Cap, CapRow, grouped};
use crate::state::{Activity, Game, Panel};

/// La pagina aperta su un personaggio.
#[derive(Clone, Debug, Default)]
pub struct Improve {
    /// L'ultima proposta calcolata; assente = la prima è in arrivo.
    plan: Option<Result<Plan, String>>,
    /// Cresce quando cambia ciò da cui si calcola; `have` è quello della proposta che c'è.
    want: u64,
    have: u64,
    computing: bool,
}

/// Una proposta da calcolare altrove.
pub struct PlanJob {
    role: String,
    want: u64,
    profile: GameProfile,
    catalog: Catalog,
    inventory: Inventory,
    limits: Limits,
    others: Others,
}

pub struct Planned {
    role: String,
    want: u64,
    plan: Result<Plan, String>,
}

impl PlanJob {
    pub fn run(self) -> Planned {
        Planned { plan: self.plan(), role: self.role, want: self.want }
    }

    fn plan(&self) -> Result<Plan, String> {
        let guide = self.catalog.guides.iter().find(|g| g.role == self.role).ok_or("Non c'è una guida per questo personaggio: non so cosa gli serve.")?;
        if unread(&self.profile, &self.inventory, &self.role) {
            return Err("Non tutti i pezzi che indossa sono stati letti: prima rileggilo dal gioco.".into());
        }
        let judge = Judge { profile: &self.profile, catalog: &self.catalog, guide };
        judge.plan(&self.inventory, &self.limits, &self.others).ok_or("I pezzi che indossa stanno in posti che la build consigliata non prevede: cambiare disposizione si fa a mano.".into())
    }
}

/// Un pezzo da potenziare, come si legge.
#[derive(Clone, Debug, PartialEq)]
pub struct TryRow {
    pub id: String,
    pub name: String,
    pub slot: String,
    pub level: u32,
    pub max_level: u32,
    /// Lo indossa già: si finisce quello che ha.
    pub own: bool,
    /// (nome, punteggio) di ciò che batterebbe; assente = posto vuoto, o è lui stesso.
    pub instead_of: Option<(String, Option<f64>)>,
    pub chance: f64,
    /// Punti in più in media sul personaggio intero.
    pub gain: f64,
    pub cost: Vec<(String, u64)>,
    /// Coi materiali interi, che il gioco non divide. Assente = non misurato in questo gioco.
    pub worst: Option<Vec<(String, u64)>>,
}

/// Una risorsa: quanto si può spendere al massimo, il tetto e quanto se ne ha. Quelle senza limite ci sono e lo dicono; quelle non
/// dichiarate ci sono se un pezzo le costa, perché sono loro a fermarlo.
#[derive(Clone, Debug, PartialEq)]
pub struct Purse {
    pub id: String,
    pub name: String,
    /// Mai oltre il tetto, se c'è: il caso peggiore se si sa, altrimenti il costo teorico.
    pub most: u64,
    /// Per finire tutti i pezzi nei limiti: in teoria, e nel caso peggiore.
    pub need: u64,
    pub worst: Option<u64>,
    /// Quanti di quei pezzi, nell'ordine, il tetto lascia finire anche nel caso peggiore.
    pub covers: Option<usize>,
    pub cap: Cap,
    /// Nelle ultime 24 ore, con le altre ricerche dello stesso gioco.
    pub day: Cap,
    /// Fin dove arriva il cursore del tetto.
    pub top: u64,
    /// Assente = non letto.
    pub owned: Option<u64>,
}

/// Un pezzo tolto a un altro personaggio.
#[derive(Clone, Debug, PartialEq)]
pub struct TakeRow {
    pub gear: String,
    pub name: String,
    pub from: String,
    pub from_name: String,
    /// Punti sul pezzo, per chi riceve e per chi cede. Assente = manca la guida di chi cede.
    pub gains: f64,
    pub loses: Option<f64>,
    /// Cosa indosserà chi cede; assente = resta col posto vuoto.
    pub instead: Option<String>,
}

/// La proposta come si legge.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    /// Equipaggiamento di oggi, 0-100, e quanto varrebbe coi soli scambi, senza spendere.
    pub now: f64,
    pub free: f64,
    /// Tutti quelli che passano la probabilità minima, dal più conveniente; i primi `fit` stanno nei limiti.
    pub tries: Vec<TryRow>,
    pub fit: usize,
    pub purses: Vec<Purse>,
    pub takes: Vec<TakeRow>,
    /// Pezzi adatti lasciati fuori perché non letti per intero.
    pub unread: usize,
}

/// Ciò che un pezzo è costato e cosa ne è uscito.
#[derive(Clone, Debug, PartialEq)]
pub struct Bought {
    pub id: String,
    pub name: String,
    pub slot: String,
    pub from: u32,
    pub to: u32,
    /// Secondarie scoperte o cresciute: (nome, valore, percento).
    pub subs: Vec<(String, f64, bool)>,
    pub score: Option<f64>,
    pub cost: Vec<(String, u64)>,
    /// Ora lo indossa. Falso = non è bastato, o il lavoro non è finito.
    pub worn: bool,
}

impl Purse {
    /// Come la conferma la dice. `None` = ha un tetto e questo giro non la tocca.
    pub fn line(&self) -> Option<String> {
        let limit = match self.cap {
            Cap::Undeclared => return Some(format!("{}: non dichiarata nei limiti, non la spende. I pezzi che la costano restano fuori.", self.name)),
            Cap::Unlimited if self.most == 0 => return Some(format!("{}: nessun limite, ma questo giro non la spende.", self.name)),
            Cap::Max(_) if self.most == 0 => return None,
            Cap::Unlimited => "nessun limite".to_owned(),
            Cap::Max(max) => format!("tetto {}", grouped(max)),
        };
        let day = self.day.max().map_or(String::new(), |max| format!(", al più {} nelle ultime 24 ore", grouped(max)));
        let owned = self.owned.map_or_else(|| "posseduto non letto".to_owned(), |v| format!("hai {}", grouped(v)));
        let sure = if self.worst.is_some() { "anche nel caso peggiore" } else { "in teoria" };
        Some(format!("{}: al massimo {} {sure} ({limit}{day}, {owned}).", self.name, grouped(self.most)))
    }
}

/// Una risorsa di un ordine: speso contro tetto, anche se il tetto non c'è.
#[derive(Clone, Debug, PartialEq)]
pub struct Used {
    pub id: String,
    pub name: String,
    pub spent: u64,
    pub cap: Cap,
}

impl Used {
    pub fn text(&self) -> String {
        match self.cap {
            Cap::Max(max) => format!("{} / {}", grouped(self.spent), grouped(max)),
            Cap::Unlimited => format!("{} · nessun limite", grouped(self.spent)),
            Cap::Undeclared if self.spent == 0 => "non dichiarata · non la spende".into(),
            Cap::Undeclared => format!("{} · non dichiarata", grouped(self.spent)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Close {
    /// Finito.
    Done,
    /// Fermato: si riprende da lì.
    Open,
    /// C'è un tasto senza esito, o qualcosa non torna: prima di un ordine nuovo va ripreso o chiuso.
    Doubt,
}

/// L'ordine in corso o l'ultimo.
#[derive(Clone, Debug, PartialEq)]
pub struct Story {
    pub role: String,
    pub role_name: String,
    /// Una prova: niente è stato speso.
    pub dry: bool,
    pub before: f64,
    /// Assente = non ancora misurato.
    pub after: Option<f64>,
    pub used: Vec<Used>,
    /// (toccati, massimo).
    pub pieces: (usize, usize),
    pub bought: Vec<Bought>,
    /// «Nome → Personaggio, al posto di …».
    pub moved: Vec<String>,
    /// I pezzi che restano da equipaggiare, scritti come `moved`.
    pub left: Vec<String>,
    /// Cosa fa il pulsante di ripresa: di chi è il lavoro e quanti pezzi mancano.
    pub resume: String,
    /// Assente = in corso.
    pub end: Option<(Close, String)>,
}

/// Perché non si può partire.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Blocked {
    pub dry: Option<String>,
    pub real: Option<String>,
}

impl Game {
    fn costs(&self, cost: &Cost) -> Vec<(String, u64)> {
        cost.iter().map(|(k, v)| (self.resource_name(k), *v)).collect()
    }

    pub(crate) fn gear(&self, id: &str) -> Option<&Gear> {
        self.data.inventory.ready()?.gear.iter().find(|g| g.id == id)
    }

    fn guide_of(&self, role: &str, mode: Option<&str>) -> Option<&RoleGuide> {
        self.guides().iter().find(|g| g.role == role && mode.is_none_or(|m| g.mode == m))
    }

    fn try_row(&self, plan: &Plan, t: &Try, guide: Option<&RoleGuide>) -> Option<TryRow> {
        let (profile, g, post) = (&self.data.profile, self.gear(&t.gear)?, &plan.posts[t.post]);
        let worn = post.worn.as_ref().filter(|w| **w != g.id).and_then(|w| self.gear(w));
        Some(TryRow {
            id: g.id.clone(),
            name: g.name.clone(),
            slot: self.label(&g.slot),
            level: g.level,
            max_level: profile.rarity(g.rarity)?.max_level(),
            own: post.worn.as_ref() == Some(&g.id),
            instead_of: worn.map(|w| (w.name.clone(), guide.and_then(|x| score::gear(profile, x, w)))),
            chance: t.chance,
            gain: t.gain / profile.pieces as f64,
            cost: self.costs(&t.cost),
            worst: self.worst(t).map(|c| self.costs(&c)),
        })
    }

    fn worst(&self, t: &Try) -> Option<Cost> {
        let gear = self.gear(&t.gear)?;
        Some(worst(self.data.profile.rarity(gear.rarity)?, &t.cost, gear.level, self.data.whole.as_ref()?))
    }

    fn take_row(&self, t: &Take) -> Option<TakeRow> {
        Some(TakeRow {
            gear: t.gear.clone(),
            name: self.gear(&t.gear)?.name.clone(),
            from: t.from.clone(),
            from_name: self.role_name(&t.from),
            gains: t.gains,
            loses: t.loses,
            instead: t.instead.as_ref().and_then(|id| self.gear(id)).map(|g| g.name.clone()),
        })
    }

    fn offer(&self, role: &str, plan: &Plan) -> Offer {
        let guide = self.guide_of(role, None);
        // Gli stessi che entrano in `most`.
        let fits = |t: &&Try| self.limits.allows(&Bill::default(), &Bill::default(), &t.bill());
        let (fit, out): (Vec<&Try>, Vec<&Try>) = plan.tries.iter().partition(fits);
        let first = fit.len().min(self.limits.max_pieces);
        let owned = self.data.inventory.ready().map(|i| &i.resources);
        let tried = &fit[..first];
        let worst: Option<Vec<Cost>> = tried.iter().map(|t| self.worst(t)).collect();
        let of = |cost: &Cost, id: &str| cost.get(id).copied().unwrap_or(0);
        let purse = |CapRow { id, name, cap, day, top }: CapRow| {
            let each: Option<Vec<u64>> = worst.as_ref().map(|all| all.iter().map(|c| of(c, &id)).collect());
            // Senza dichiararla non se ne spende.
            let most = match cap { Cap::Max(max) => max, Cap::Unlimited => u64::MAX, Cap::Undeclared => 0 }.min(day.max().unwrap_or(u64::MAX));
            let total = each.as_ref().map(|e| e.iter().sum::<u64>());
            Purse {
                most: total.unwrap_or_else(|| of(&plan.most, &id)).min(most),
                need: tried.iter().map(|t| of(&t.cost, &id)).sum(),
                worst: total,
                covers: each.map(|e| (1..=e.len()).take_while(|n| e[..*n].iter().sum::<u64>() <= most).count()),
                owned: owned.and_then(|o| o.get(&id)).copied(),
                id,
                name,
                cap,
                day,
                top,
            }
        };
        let asked = |id: &String| plan.tries.iter().any(|t| t.cost.contains_key(id));
        let purses = self.caps().into_iter().filter(|c| c.cap != Cap::Undeclared || asked(&c.id)).map(purse).collect();
        Offer {
            now: plan.now,
            free: plan.free,
            tries: fit.into_iter().chain(out).filter_map(|t| self.try_row(plan, t, guide)).collect(),
            fit: first,
            purses,
            takes: plan.takes.iter().filter_map(|t| self.take_row(t)).collect(),
            unread: plan.unread,
        }
    }

    /// L'ordine in corso o l'ultimo, di qualunque personaggio.
    pub fn story(&self) -> Option<Story> {
        let j = self.data.journal.ready()?;
        let (order, profile) = (&j.order, &self.data.profile);
        let guide = self.guide_of(&order.role, Some(&order.mode));
        let mut bought: Vec<Bought> = Vec::new();
        let mut costs: Vec<Cost> = Vec::new();
        for s in &j.steps {
            let at = bought.iter().position(|b| b.id == s.before.id).unwrap_or_else(|| {
                let (id, name) = (s.before.id.clone(), s.before.name.clone());
                bought.push(Bought { id, name, slot: self.label(&s.before.slot), from: s.before.level, to: 0, subs: Vec::new(), score: None, cost: Vec::new(), worn: false });
                costs.push(Cost::new());
                bought.len() - 1
            });
            let b = &mut bought[at];
            (b.to, b.score) = (s.after.level, guide.and_then(|g| score::gear(profile, g, &s.after)));
            for sub in s.after.subs.iter().filter(|n| !s.before.subs.contains(n)) {
                let name = self.stat_name(&sub.stat);
                let percent = profile.stats.iter().any(|d| d.id == sub.stat && d.percent);
                b.subs.retain(|(n, _, p)| (n, *p) != (&name, percent));
                b.subs.push((name, sub.value, percent));
            }
            b.worn = j.moved.iter().any(|m| m.to.gear == b.id && m.to.role == order.role) || (order.posts.iter().any(|p| p.worn.as_ref() == Some(&b.id)) && !j.moved.iter().any(|m| m.to.replaces.as_ref() == Some(&b.id)));
            ludus_gear::cost::add(&mut costs[at], &s.cost);
        }
        for (b, cost) in bought.iter_mut().zip(&costs) {
            b.cost = self.costs(cost);
        }
        let line = |to: &Move, name: &str, instead_of: Option<&str>| {
            let instead = instead_of.map_or(String::new(), |name| format!(", al posto di {name}"));
            let from = to.from.as_ref().map_or(String::new(), |f| format!(" (era di {})", self.role_name(f)));
            format!("{name}{from} → {}{instead}", self.role_name(&to.role))
        };
        // La principale distingue due pezzi omonimi: «Jué al posto di Jué» non direbbe niente.
        let called = |g: &Gear| format!("{} ({})", g.name, self.stat_name(&g.main));
        let moved = j.moved.iter().map(|m| line(&m.to, &called(&m.gear), m.instead_of.as_ref().map(called).as_deref()));
        // Fermato prima di cominciare, uno scambio deciso non è ancora passato in `moves`.
        let waiting = order.wear.as_ref().filter(|_| j.raised.is_none()).map_or(&j.moves, |w| &w.moves);
        let name = |id: &String| self.gear(id).map_or(id.clone(), called);
        let left: Vec<String> = waiting.iter().map(|m| line(m, &name(&m.gear), m.replaces.as_ref().map(name).as_deref())).collect();
        let who = self.role_name(&order.role);
        let resume = match left.len() {
            0 if order.dry => format!("Riprendi la prova su {who}"),
            0 => format!("Riprendi il lavoro su {who}"),
            1 => format!("Riprendi {who}: 1 pezzo da equipaggiare"),
            n => format!("Riprendi {who}: {n} pezzi da equipaggiare"),
        };
        // Anche ciò che costerebbe e non si spende, perché nei limiti dell'ordine non è nominato.
        let costs: Vec<Cost> = profile.rarities.iter().map(|r| r.cost_from(0)).collect();
        let used: BTreeSet<&String> = order.limits.budget.keys().chain(&order.limits.unlimited).chain(j.spent.keys()).chain(costs.iter().flat_map(Cost::keys)).collect();
        Some(Story {
            role: order.role.clone(),
            role_name: self.role_name(&order.role),
            dry: order.dry,
            before: j.before,
            after: j.after,
            used: used.into_iter().map(|k| Used { id: k.clone(), name: self.resource_name(k), spent: j.spent.get(k).copied().unwrap_or(0), cap: Cap::of(&order.limits, k) }).collect(),
            pieces: (bought.len(), order.limits.max_pieces),
            moved: moved.collect(),
            bought,
            left,
            resume,
            end: j.end.as_ref().map(|end| self.ending(j, end)),
        })
    }

    fn ending(&self, j: &Journal, end: &End) -> (Close, String) {
        if let Some(p) = &j.pending {
            let what = if let Act::Level(to) = p.act { format!("portarlo a +{to}") } else { "scoprire una secondaria".into() };
            let why = if let End::Doubt(why) = end { format!(" ({why})") } else { String::new() };
            return (Close::Doubt, format!("Su «{}» ho premuto per {what} e non so com'è finita{why}. Riprendendo lo guardo nel gioco prima di ogni altra cosa.", p.before.name));
        }
        if j.order.dry {
            let n = j.would.len();
            return match end {
                End::Doubt(why) => (Close::Doubt, format!("Prova fermata, non ho speso niente: {why}.")),
                End::Stopped => (Close::Done, "Prova fermata da te: non ho speso niente.".into()),
                _ => (Close::Done, format!("Prova finita, non ho speso niente: {n} potenziament{} fino alla conferma e ritorno.", if n == 1 { "o" } else { "i" })),
            };
        }
        let close = if unsettled(j) { Close::Doubt } else { Close::Done };
        match end {
            End::Finished => (close, "Finito: nessun altro pezzo ha una probabilità sufficiente.".into()),
            End::Limit => (close, "Finito: il pezzo seguente non sta nei limiti che hai messo.".into()),
            End::NoMaterials => (close, "Finito: nel gioco non ci sono più materiali.".into()),
            End::Stopped => (if close == Close::Done { Close::Open } else { close }, "Fermato da te. Si può riprendere da qui.".into()),
            End::Doubt(why) => (Close::Doubt, format!("Mi sono fermato perché qualcosa non torna: {why}.")),
        }
    }
}

impl Panel {
    /// Apre la pagina su un personaggio.
    pub fn open_improve(&mut self, role: &str) {
        if self.detail.as_ref().is_none_or(|d| d.row.id != role) {
            self.select(Some(role));
        }
        if self.improve.is_none() {
            self.improve = Some(Improve { want: 1, ..Improve::default() });
        }
    }

    pub fn close_improve(&mut self) {
        self.improve = None;
    }

    /// È cambiato qualcosa da cui dipendono la proposta e il verdetto sugli obiettivi.
    pub fn replan(&mut self) {
        self.aims_changed();
        if let Some(page) = &mut self.improve {
            page.want += 1;
        }
    }

    pub fn change_others(&mut self, change: impl FnOnce(&mut Others)) {
        change(&mut self.others);
        self.replan();
    }

    /// La proposta da calcolare adesso, una alla volta. Mentre un ordine va avanti i pezzi cambiano a ogni passo: si aspetta la fine.
    pub fn plan_job(&mut self) -> Option<PlanJob> {
        if matches!(self.activity, Activity::Improving { .. }) {
            return None;
        }
        let role = self.detail.as_ref()?.row.id.clone();
        let game = self.game.as_ref()?;
        let page = self.improve.as_mut().filter(|p| !p.computing && p.have != p.want)?;
        let (Loaded::Ready(catalog), Loaded::Ready(inventory)) = (&game.data.catalog, &game.data.inventory) else {
            (page.plan, page.have) = (Some(Err("Mancano il catalogo o i pezzi letti di questo gioco.".into())), page.want);
            return None;
        };
        page.computing = true;
        Some(PlanJob { role, want: page.want, profile: game.data.profile.clone(), catalog: catalog.clone(), inventory: inventory.clone(), limits: game.limits.clone(), others: self.others.clone() })
    }

    pub fn planned(&mut self, done: Planned) {
        let here = self.detail.as_ref().is_some_and(|d| d.row.id == done.role);
        // Una pagina chiusa e riaperta ha un conto suo: una proposta di prima non le appartiene.
        if let Some(page) = self.improve.as_mut().filter(|p| here && p.computing) {
            (page.plan, page.have, page.computing) = (Some(done.plan), done.want, false);
        }
    }

    /// La proposta. Il secondo valore è vero se se ne sta calcolando una più nuova. `None` = la prima è in arrivo.
    pub fn offer(&self) -> Option<(Result<Offer, String>, bool)> {
        let (page, game, detail) = (self.improve.as_ref()?, self.game.as_ref()?, self.detail.as_ref()?);
        let plan = page.plan.as_ref()?;
        Some((plan.as_ref().map(|p| game.offer(&detail.row.id, p)).map_err(Clone::clone), page.have != page.want))
    }

    /// Cosa impedisce di partire adesso.
    pub fn blocked(&self) -> Blocked {
        let all = |why: &str| Blocked { dry: Some(why.into()), real: Some(why.into()) };
        let (Some(page), Some(game)) = (&self.improve, &self.game) else { return all("Nessun personaggio aperto.") };
        if self.activity != Activity::Idle {
            return all("Ludus sta già usando il gioco.");
        }
        if let Some(error) = game.data.limits.error() {
            return all(&format!("I limiti di spesa non si leggono: {error}"));
        }
        match &game.data.journal {
            Loaded::Failed(error) => return all(&format!("Il registro delle spese non si legge: {error}")),
            Loaded::Ready(j) if unsettled(j) => return all("C'è un lavoro rimasto a metà: prima va ripreso o chiuso."),
            _ => {}
        }
        let Some(Ok(plan)) = page.plan.as_ref().filter(|_| page.have == page.want) else { return all("Sto ancora facendo i conti.") };
        if self.edit.draft.is_some() {
            return all("C'è una bozza aperta: prima va salvata o scartata.");
        }
        if !plan.tries.is_empty() && !game.limits.any(&game.data.profile) {
            return all(&format!("Non parto: {NO_LIMIT}."));
        }
        let missing = &game.data.missing;
        let take = missing.take.clone().filter(|_| !plan.takes.is_empty());
        let idle = (plan.tries.is_empty() && plan.free <= plan.now).then(|| "Con questi limiti non c'è niente da migliorare.".to_owned());
        let say = |why: &Option<String>| why.as_ref().map(|w| format!("Non posso ancora farlo in questo gioco: {w}."));
        Blocked {
            dry: idle.clone().or(plan.tries.is_empty().then(|| "Non c'è niente da potenziare: una prova non avrebbe nulla da provare.".into())).or(say(&missing.dry)),
            real: idle.or(say(&missing.real.clone().or(take))),
        }
    }

    /// Il comando per partire con la proposta mostrata. `None` = [`Panel::blocked`] dice perché.
    pub fn improve(&self, dry: bool) -> Option<Command> {
        let blocked = self.blocked();
        if if dry { blocked.dry } else { blocked.real }.is_some() {
            return None;
        }
        let game = self.game.as_ref()?;
        let (role, Ok(plan)) = (&self.detail.as_ref()?.row.id, self.improve.as_ref()?.plan.as_ref()?) else { return None };
        let order = plan.order(&game.id, game.guide_of(role, None)?, &game.limits, dry);
        Some(Command::Improve { game: game.id.clone(), start: Start::New(order), guides: game.guides().to_vec() })
    }

    /// Il comando per riprendere l'ordine rimasto aperto.
    pub fn resume_order(&self) -> Option<Command> {
        let game = self.game.as_ref().filter(|_| self.activity == Activity::Idle)?;
        game.data.journal.ready().filter(|j| j.open())?;
        Some(Command::Improve { game: game.id.clone(), start: Start::Resume, guides: game.guides().to_vec() })
    }

    /// Il comando per mettere via l'ultimo ordine.
    pub fn close_order(&self) -> Option<Command> {
        let game = self.game.as_ref().filter(|_| self.activity == Activity::Idle)?;
        game.data.journal.ready().map(|_| Command::CloseOrder { game: game.id.clone() })
    }
}
