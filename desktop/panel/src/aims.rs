//! Gli obiettivi di un personaggio come si leggono e si cambiano, e il verdetto in frasi. I conti stanno in [`ludus_gear::report`] e
//! [`ludus_gear::aim`] e girano fuori dal filo della finestra ([`AimJob`]); le modifiche passano dalla bozza di [`crate::edit`], che dice
//! prima cosa cambia nelle etichette.

use std::collections::BTreeMap;

use ludus_gear::aim::Verdict;
use ludus_gear::aims::{AimField, AimValue, Range, stats};
use ludus_gear::choices::Field;
use ludus_gear::improve::Others;
use ludus_gear::report::{Means, Wants, judge, wants};
use ludus_gear::swaps::Aim;
use ludus_gear::total::Bound;
use ludus_gear::words::decimal;
use ludus_gear::{Catalog, Choices};
use ludus_tour::Files;

use crate::data::Loaded;
use crate::limits::Cap;
use crate::state::{Activity, Game, Panel, PieceRow};

mod words;

pub use words::odds;
use words::{Names, gap, together};

/// La pagina degli obiettivi.
#[derive(Clone, Debug, Default)]
pub struct Aims {
    /// Il personaggio aperto.
    open: Option<String>,
    /// Cresce quando cambia ciò da cui si calcola, e non riparte mai: la risposta a una domanda vecchia si riconosce sempre.
    want: u64,
    running: Option<u64>,
    shown: Option<Shown>,
}

#[derive(Clone, Debug)]
struct Shown {
    want: u64,
    mode: String,
    told: Result<Told, String>,
}

/// Un verdetto da calcolare altrove.
pub struct AimJob {
    want: u64,
    role: String,
    mode: String,
    game: Game,
    others: Others,
}

pub struct Aimed(Shown);

/// Ciò che la pagina mostra.
#[derive(Clone, Debug, PartialEq)]
pub struct Told {
    /// Prima gli obbligatori, poi i «se possibile»; in ogni gruppo il più importante per primo.
    pub rows: Vec<AimRow>,
    /// Le statistiche del totale che non hanno ancora una riga: (id, nome).
    pub more: Vec<(String, String)>,
    /// Le scelte di set ammesse, la preferita per prima: (nome, pezzi).
    pub sets: Vec<Vec<(String, usize)>>,
    /// Cosa si fa crescere, rispettato il resto.
    pub grow: String,
    /// Le soglie che valgono solo in battaglia, e qui non contano.
    pub battle: Vec<String>,
    /// Il totale di oggi è letto nel gioco, e non calcolato.
    pub read: bool,
    /// Assente = nessun obiettivo obbligatorio.
    pub verdict: Option<VerdictView>,
    /// Gli obiettivi senza le modifiche dell'utente: servono a cambiarli.
    start: Option<Aim>,
    order: Vec<String>,
}

/// Di chi è un valore.
#[derive(Clone, Debug, PartialEq)]
pub enum Whose {
    Yours,
    Guide(String),
    /// Una regola di partenza, che non viene da una guida.
    Rule(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct End {
    pub value: f64,
    pub text: String,
    pub whose: Whose,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AimRow {
    pub stat: String,
    pub name: String,
    pub percent: bool,
    /// «61,5 %». Assente = non si sa.
    pub now: Option<String>,
    /// Falso = `now` è calcolato e mai letto nel gioco: si scrive accanto al numero.
    pub read: bool,
    pub least: Option<End>,
    pub most: Option<End>,
    /// Falso = «se possibile».
    pub must: bool,
    /// Oggi è rispettato. `None` = non si sa.
    pub met: Option<bool>,
    /// Lo sarebbe coi pezzi del verdetto. `None` = quella build non c'è ancora.
    pub then: Option<bool>,
    /// Senza le modifiche dell'utente, «almeno 50 %». Assente = questa riga non ci sarebbe.
    pub start: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Unknown,
    Already,
    Owned,
    Upgrading,
    Farming,
    Unlikely,
    Impossible,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VerdictView {
    pub kind: Kind,
    /// Il verdetto in una o due frasi.
    pub text: String,
    /// Ciò che lo limita: non certo, ricerca non finita, probabilità supposte.
    pub notes: Vec<String>,
    /// Si può passare a spendere.
    pub may_spend: bool,
    pub swaps: Vec<SwapRow>,
    pub forecast: Option<ForecastView>,
    pub offers: Vec<OfferRow>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SwapRow {
    /// Assente = il posto è vuoto.
    pub out: Option<PieceRow>,
    pub into: PieceRow,
    /// (id, nome) di chi lo indossa adesso. Assente = è libero.
    pub from: Option<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ForecastView {
    pub chance: f64,
    /// Quanto può sbagliare la stima, in più o in meno.
    pub margin: f64,
    /// I pezzi che si potenzierebbero, dal più conveniente.
    pub pieces: Vec<PieceRow>,
    pub costs: Vec<CostRow>,
    /// Livellamenti: in media, e una volta su dieci almeno.
    pub levelings: (f64, f64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct CostRow {
    pub id: String,
    pub name: String,
    pub mean: u64,
    /// Una volta su dieci se ne spende almeno così.
    pub unlucky: u64,
    pub cap: Cap,
    /// Assente = non letto.
    pub owned: Option<u64>,
}

/// Un compromesso, pronto per [`Panel::take_offer`].
#[derive(Clone, Debug, PartialEq)]
pub struct OfferRow {
    /// «Crit. Rate almeno 80 %, Crit. DMG almeno 212 %», con «(da confermare)» dove il limite può ammettere un po' di più.
    pub text: String,
    /// Quanto è probabile arrivarci.
    pub verdict: String,
    asked: Vec<Bound>,
}

/// A che punto è un personaggio, per l'elenco.
#[derive(Clone, Debug, PartialEq)]
pub enum AimState {
    Reached,
    /// Lo dicono i conti: nel gioco il totale non si è letto.
    Reckoned,
    /// Ciò che manca, già scritto.
    Short(Vec<String>),
    NoAim,
    Unknown(String),
}

impl AimState {
    pub fn text(&self) -> String {
        match self {
            Self::Reached => "obiettivo raggiunto".into(),
            Self::Reckoned => "obiettivo raggiunto secondo i conti, da leggere nel gioco".into(),
            Self::Short(all) => format!("manca {}", all.join(", ")),
            Self::NoAim => "nessun obiettivo".into(),
            Self::Unknown(why) => format!("non lo so ancora: {why}"),
        }
    }
}

impl AimJob {
    pub fn run(mut self) -> Aimed {
        let told = self.tell();
        Aimed(Shown { want: self.want, mode: self.mode, told })
    }

    fn tell(&mut self) -> Result<Told, String> {
        let wanted = self.game.data.book.ready().map(|b| b.now.guides(&self.game.calculated));
        if let Loaded::Ready(catalog) = &mut self.game.data.catalog {
            if let Some(guides) = wanted {
                catalog.guides = guides;
            }
            // La modalità che si guarda è quella che si giudica.
            catalog.guides.sort_by_key(|g| g.role != self.role || g.mode != self.mode);
        }
        let game = &self.game;
        if let Some(error) = game.data.limits.error() {
            return Err(format!("I limiti di spesa non si leggono: {error}"));
        }
        let Loaded::Ready(inventory) = &game.data.inventory else { return Err("Mancano i pezzi letti di questo gioco.".into()) };
        let Loaded::Ready(catalog) = &game.data.catalog else { return Err("Manca il catalogo di questo gioco.".into()) };
        let ground = game.data.ground.as_ref().map_err(|e| format!("Gli obiettivi di partenza non si leggono: {e}"))?;
        let choices = game.book()?.now;
        let sentence = |e: String| format!("Non posso giudicarlo: {e}.");
        let data = ground.data(&game.data.profile, catalog, inventory, &choices);
        let now = wants(&data, &self.role).map_err(sentence)?;
        // Chi non ha una guida calcolata ha solo ciò che ha scritto l'utente.
        let (plain, none) = (Catalog { guides: game.calculated.clone(), ..catalog.clone() }, Choices::default());
        let start = wants(&ground.data(&game.data.profile, &plain, inventory, &none), &self.role).ok().map(|w| w.aim);

        let asked = together(&now.aim.bounds);
        let (names, today) = (Names { game, role: &self.role }, now.now.clone().unwrap_or_default());
        let clash = asked.iter().find(|b| b.min.zip(b.max).is_some_and(|(min, max)| min > max));
        let (verdict, wishes) = if let Some(b) = clash {
            let text = format!("Non si può: {} non stanno insieme. Cambia uno dei due.", names.request(b));
            (Some(VerdictView { kind: Kind::Impossible, text, notes: Vec::new(), may_spend: false, swaps: Vec::new(), forecast: None, offers: Vec::new() }), None)
        } else if asked.is_empty() {
            (None, None)
        } else {
            let files = Files { games: Default::default(), data: game.data.dir.clone() };
            let spent = files.today(&game.data.profile).map_err(|e| format!("Il registro delle spese non si legge: {e}"))?;
            let means = Means { limits: &game.limits, today: &spent, others: &self.others };
            let judged = judge(&data, &self.role, &[asked], &means).map_err(sentence)?.pop().ok_or("Nessuna risposta.")?;
            // I numeri vicini valgono coi pezzi perfetti: quanto è probabile arrivarci lo dice il loro verdetto.
            let near = if let Verdict::Impossible { compromises, .. } = &judged.answer.verdict { &compromises[..] } else { &[] };
            let each = judge(&data, &self.role, &near.iter().map(|c| c.asked.clone()).collect::<Vec<_>>(), &means).map_err(sentence)?;
            (Some(names.verdict(&judged, near, &each)), judged.answer.wishes)
        };
        let edits = choices.mode(&self.role, &self.mode);
        let rows = names.rows(&now.aim, start.as_ref(), edits, (&today, &now.computed), wishes.as_deref());
        let share = |id: &String| catalog.bases.as_ref().is_some_and(|b| b.scaled.iter().any(|(flat, pct)| pct == id && flat != id));
        let more = today.keys().filter(|s| !share(s) && !rows.iter().any(|r| r.stat == **s)).map(|s| (s.clone(), game.stat_name(s))).collect();
        let Wants { aim, sets, battle, read, .. } = now;
        let battle = battle.iter().map(|t| names.battle(t)).collect();
        Ok(Told { rows, more, sets, grow: names.grow(&aim), battle, read, verdict, start, order: stats(&aim) })
    }
}

impl Game {
    /// A che punto è ognuno, nella modalità in uso. Solo somme: il verdetto si calcola per uno alla volta.
    pub(crate) fn aim_states(&self) -> BTreeMap<String, AimState> {
        let (Some(catalog), Some(inventory)) = (self.data.catalog.ready(), self.data.inventory.ready()) else { return Default::default() };
        let ready = self.data.ground.as_ref().map_err(Clone::clone).and_then(|g| Ok((g, self.book()?.now)));
        let state = |role: &str| {
            let (ground, choices) = ready.as_ref().map_err(Clone::clone)?;
            let w = wants(&ground.data(&self.data.profile, catalog, inventory, choices), role)?;
            let asked = together(&w.aim.bounds);
            if asked.is_empty() {
                return Ok(AimState::NoAim);
            }
            let guess = |stat: &String| w.computed.contains(stat);
            let (now, names) = (w.now?, Names { game: self, role });
            let missing = |b: &Bound| {
                let Some(now) = now.get(&b.stat) else { return Some(Err(format!("nel totale manca {}", names.stat(&b.stat)))) };
                let d = gap(b, *now)?;
                // Arrotondato in su: chi aggiunge ciò che legge ci arriva.
                let step = if names.percent(&b.stat) { 10.0 } else { 1.0 };
                let d = ((d.abs() * step - 1e-6).ceil() / step).copysign(d);
                Some(Ok(format!("{} ({}{})", names.stat(&b.stat), if d < 0.0 { names.total(&b.stat, -d) } else { format!("{} di troppo", names.total(&b.stat, d)) }, if guess(&b.stat) { ", calcolato" } else { "" })))
            };
            let short = asked.iter().filter_map(missing).collect::<Result<Vec<_>, String>>()?;
            Ok(if short.is_empty() && asked.iter().any(|b| guess(&b.stat)) { AimState::Reckoned } else if short.is_empty() { AimState::Reached } else { AimState::Short(short) })
        };
        inventory.roles.iter().map(|r| (r.id.clone(), state(&r.id).unwrap_or_else(AimState::Unknown))).collect()
    }
}

impl Panel {
    /// Apre gli obiettivi di un personaggio.
    pub fn open_aims(&mut self, role: &str) {
        if self.detail.as_ref().is_none_or(|d| d.row.id != role) {
            self.select(Some(role));
        }
        if self.aims.open.as_deref() != Some(role) {
            self.close_aims();
            self.aims.open = Some(role.to_owned());
        }
    }

    pub fn close_aims(&mut self) {
        self.aims = Aims { want: self.aims.want + 1, ..Aims::default() };
    }

    /// È cambiato qualcosa da cui dipende il verdetto.
    pub(crate) fn aims_changed(&mut self) {
        self.aims.want += 1;
    }

    /// Il verdetto da calcolare adesso, uno alla volta. Con una bozza aperta vale ciò che la bozza dice, senza aspettarne
    /// l'effetto sulle etichette, che dura cento volte tanto.
    pub fn aim_job(&mut self) -> Option<AimJob> {
        let (page, mode) = (&self.aims, &self.edit.mode);
        let role = page.open.clone()?;
        let fresh = page.shown.as_ref().is_some_and(|s| s.want == page.want && s.mode == *mode);
        if fresh || page.running.is_some() || matches!(self.activity, Activity::Improving { .. }) {
            return None;
        }
        let mut game = self.game.clone()?;
        if let Some(draft) = &self.edit.draft {
            game.data.book = Loaded::Ready(draft.book().clone());
        }
        self.aims.running = Some(self.aims.want);
        Some(AimJob { want: self.aims.want, role, mode: self.edit.mode.clone(), game, others: self.others.clone() })
    }

    /// Una risposta a una pagina chiusa intanto si butta; quella a una domanda già cambiata si mostra come vecchia.
    pub fn aimed(&mut self, Aimed(shown): Aimed) {
        if self.aims.running == Some(shown.want) {
            (self.aims.running, self.aims.shown) = (None, Some(shown));
        }
    }

    /// Gli obiettivi e il verdetto. Il secondo valore è vero se se ne aspetta uno più nuovo. `None` = il primo è in arrivo.
    pub fn aims(&self) -> Option<(Result<&Told, &str>, bool)> {
        let shown = self.aims.shown.as_ref().filter(|s| s.mode == self.edit.mode)?;
        Some((shown.told.as_ref().map_err(String::as_str), shown.want != self.aims.want))
    }

    /// Cambia gli obiettivi del personaggio aperto: serve sapere da dove si parte.
    fn change_aim(&mut self, act: impl FnOnce(&mut Choices, &str, &str, &Told, &Game) -> Result<(), String>) {
        let Some(role) = self.aims.open.clone() else { return };
        let told = self.aims().map(|(told, _)| told.cloned().map_err(str::to_owned));
        let told = match told {
            Some(Ok(told)) => told,
            Some(Err(why)) => return self.notice = Some(why),
            None => return self.notice = Some("Sto ancora facendo i conti.".into()),
        };
        let mode = self.edit.mode.clone();
        self.change(|c, game| act(c, &role, &mode, &told, game));
    }

    /// Ciò che si vuole da una statistica. `None` in entrambi = più niente.
    pub fn set_aim(&mut self, stat: &str, must: bool, range: Range) {
        self.change_aim(|c, role, mode, told, game| {
            if let Some((min, max)) = range.min.zip(range.max).filter(|(min, max)| min > max) {
                return Err(format!("Per {} il minimo ({}) supera il massimo ({})", game.stat_name(stat), decimal(min, 2), decimal(max, 2)));
            }
            put(c, role, mode, told, game, stat, must, range)?;
            // Una statistica nuova va in fondo, ovunque la metterebbe il calcolo.
            let new = range != Range::default() && !told.order.iter().any(|s| s == stat);
            if new { c.set_aim(role, mode, AimValue::Order([&told.order[..], &[stat.to_owned()]].concat()), told.start.as_ref()) } else { Ok(()) }
        });
    }

    /// «Deve» o «se possibile», con gli stessi numeri.
    pub fn set_must(&mut self, stat: &str, must: bool) {
        self.change_aim(|c, role, mode, told, game| {
            let Some(row) = told.rows.iter().find(|r| r.stat == stat && r.must != must) else { return Ok(()) };
            let range = Range { min: row.least.as_ref().map(|e| e.value), max: row.most.as_ref().map(|e| e.value) };
            put(c, role, mode, told, game, stat, !must, Range::default())?;
            put(c, role, mode, told, game, stat, must, range)
        });
    }

    /// Le statistiche, la più importante per prima.
    pub fn order_aims(&mut self, order: Vec<String>) {
        self.change_aim(|c, role, mode, told, _| c.set_aim(role, mode, AimValue::Order(order), told.start.as_ref()));
    }

    /// Una riga sale o scende di un posto fra quelle dello stesso gruppo.
    pub fn move_aim(&mut self, stat: &str, must: bool, up: bool) {
        let Some((Ok(told), _)) = self.aims() else { return };
        let group: Vec<&str> = told.rows.iter().filter(|r| r.must == must).map(|r| r.stat.as_str()).collect();
        let Some(at) = group.iter().position(|s| *s == stat) else { return };
        let Some(other) = (if up { at.checked_sub(1) } else { Some(at + 1) }).and_then(|n| group.get(n)) else { return };
        let mut order = told.order.clone();
        let (Some(a), Some(b)) = (order.iter().position(|s| s == stat), order.iter().position(|s| s == other)) else { return };
        order.swap(a, b);
        self.order_aims(order);
    }

    /// Una statistica torna com'era senza le modifiche dell'utente.
    pub fn reset_aim(&mut self, stat: &str) {
        self.change_aim(|c, role, mode, told, _| {
            c.reset(role, mode, &Field::Floor(stat.into()));
            c.reset_aim(role, mode, &AimField::Cap(stat.into()));
            c.reset_aim(role, mode, &AimField::Wish(stat.into()));
            // Chi c'è solo per scelta dell'utente lascia anche il suo posto nell'ordine.
            let known = told.start.as_ref().is_some_and(|a| stats(a).iter().any(|s| s == stat));
            match c.mode(role, mode).and_then(|m| m.aim.order.clone()).filter(|_| !known) {
                Some(order) => c.set_aim(role, mode, AimValue::Order(order.into_iter().filter(|s| s != stat).collect()), told.start.as_ref()),
                None => Ok(()),
            }
        });
    }

    /// Tutti gli obiettivi tornano com'erano; set, principali e pezzi imposti restano.
    pub fn reset_aims(&mut self) {
        self.change_aim(|c, role, mode, _, _| {
            let Some(edits) = c.mode(role, mode).cloned() else { return Ok(()) };
            edits.floors.keys().for_each(|s| c.reset(role, mode, &Field::Floor(s.clone())));
            edits.aim.caps.keys().for_each(|s| c.reset_aim(role, mode, &AimField::Cap(s.clone())));
            edits.aim.wishes.keys().for_each(|s| c.reset_aim(role, mode, &AimField::Wish(s.clone())));
            [AimField::Order, AimField::Metric, AimField::Tie].iter().for_each(|f| c.reset_aim(role, mode, f));
            Ok(())
        });
    }

    /// Prende uno dei compromessi del verdetto. Ciò che non cambia resta di chi era.
    pub fn take_offer(&mut self, at: usize) {
        self.change_aim(|c, role, mode, told, game| {
            let offer = told.verdict.as_ref().and_then(|v| v.offers.get(at)).ok_or("Quel compromesso non c'è più.")?;
            for b in &offer.asked {
                put(c, role, mode, told, game, &b.stat, true, Range { min: b.min, max: b.max })?;
            }
            Ok(())
        });
    }
}

/// Scrive solo gli estremi che cambiano.
#[allow(clippy::too_many_arguments)]
fn put(c: &mut Choices, role: &str, mode: &str, told: &Told, game: &Game, stat: &str, must: bool, range: Range) -> Result<(), String> {
    let (row, start) = (told.rows.iter().find(|r| r.stat == stat && r.must == must), told.start.as_ref());
    let value = |end: fn(&AimRow) -> &Option<End>| row.and_then(|r| end(r).as_ref()).map(|e| e.value);
    if !must {
        let range = Some(range).filter(|r| *r != Range::default());
        return c.set_aim(role, mode, AimValue::Wish(stat.into(), range), start);
    }
    if value(|r| &r.least) != range.min {
        c.set_floor(role, mode, stat, range.min, game.calculated(role), start)?;
    }
    if value(|r| &r.most) != range.max {
        c.set_aim(role, mode, AimValue::Cap(stat.into(), range.max), start)?;
    }
    Ok(())
}
