//! Quale set farmare e a che punto sono i tentativi: è il calcolo di `--farm` ([`ludus_gear::wanted`]), che costa secondi e gira fuori dal
//! filo della finestra ([`HuntJob`]). Poi l'avviso per le righe nuove che Ludus non può fare da solo, e l'ordine dei personaggi.

use std::collections::BTreeMap;

use ludus_gear::counsel::Tip;
use ludus_gear::improve::Others;
use ludus_gear::report::Means;
use ludus_gear::teams::chosen;
use ludus_gear::tries::Tries;
use ludus_gear::wanted::{NeedKey, Wanted};
use ludus_tour::{Files, place_line, tries_line};

use crate::data::{Loaded, NOTICED};
use crate::farm::FarmView;
use crate::need::{NeedRow, NeedView};
use crate::state::{Activity, Game, Panel};

/// Il consiglio, o perché non c'è ancora.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Counsel {
    /// Si stanno ancora guardando i tentativi: fino ad allora nessun set si consiglia.
    #[default]
    Computing,
    Ready(CounselView),
    Failed(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CounselView {
    /// Il primo è quello da fare.
    pub tips: Vec<TipRow>,
    /// Personaggio → a che punto sono i suoi tentativi. Chi non c'è non ha niente da provare, o non è in build.
    pub tries: BTreeMap<String, TryRow>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TipRow {
    pub sets: Vec<String>,
    /// Assente = luogo non noto.
    pub place: Option<String>,
    /// (id, nome, «Corpo, Crit. Rate»).
    pub roles: Vec<(String, String, String)>,
    /// I compagni di team, senza chi è già fra i serviti.
    pub mates: Vec<String>,
    /// Ludus può farlo da solo.
    pub auto: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TryRow {
    pub text: String,
    /// Fermo solo per i limiti o i materiali: non serve farmare.
    pub stopped: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Hunts {
    /// Cresce quando cambia ciò da cui si calcola, e non riparte mai.
    want: u64,
    running: Option<u64>,
    shown: Option<u64>,
    /// Le righe di cui si è già avvisato. Assente = nessun gioco aperto.
    noticed: Option<Loaded<Vec<NeedKey>>>,
    /// Cosa scrivere quando l'avviso è davvero sullo schermo.
    next: Option<Vec<NeedKey>>,
    /// Le righe dell'avviso aperto.
    calls: Vec<NeedKey>,
}

/// Un calcolo da fare altrove.
pub struct HuntJob {
    want: u64,
    game: Game,
}

pub struct Hunted {
    want: u64,
    done: Result<Done, String>,
}

struct Done {
    counsel: CounselView,
    needs: NeedView,
    farm: FarmView,
    /// Di chi non si sa: le sue righe non si vedono, ma possono esserci ancora.
    unsure: Vec<String>,
}

impl HuntJob {
    pub fn run(self) -> Hunted {
        Hunted { want: self.want, done: self.game.hunted() }
    }
}

impl Game {
    fn hunted(&self) -> Result<Done, String> {
        let (Some(catalog), Some(inventory)) = (self.data.catalog.ready(), self.data.inventory.ready()) else { return Err("serve prima il catalogo e una lettura dei pezzi".into()) };
        if let Some(error) = self.data.limits.error().or(self.data.teams.error()) {
            return Err(error.to_owned());
        }
        let (hunt, ground, choices) = (self.data.hunt.as_ref()?, self.data.ground.as_ref()?, self.book()?.now);
        let today = Files { games: Default::default(), data: self.data.dir.clone() }.today(&self.data.profile)?;
        let teams = chosen(self.data.teams.ready().map_or(&[], Vec::as_slice), &choices);
        let means = Means { limits: &self.limits, today: &today, others: &Others::default() };
        let profile = &self.data.profile;
        let wanted = hunt.search(profile, catalog, inventory).wanted(&ground.data(profile, catalog, inventory, &choices), &means, &teams);
        let farm = self.farm_view(Some(&wanted.tips));
        let Wanted { queue, tries, tips, aside } = wanted;
        let unknown = tries.iter().filter(|(_, t)| matches!(t, Tries::Unknown(_))).map(|(id, _)| id);
        Ok(Done {
            unsure: queue.unsure.iter().map(|(id, _)| id).chain(unknown).cloned().collect(),
            counsel: CounselView {
                tips: tips.iter().map(|t| self.tip_row(t)).collect(),
                tries: tries.iter().map(|(id, t)| (id.clone(), TryRow { text: tries_line(profile, t), stopped: matches!(t, Tries::Stopped { .. }) })).collect(),
            },
            needs: self.need_view(Ok((queue, aside))),
            farm,
        })
    }

    fn tip_row(&self, t: &Tip) -> TipRow {
        let posts = |role: &String| {
            let mine = t.rows.iter().filter(|r| r.role == *role);
            let post = |r: &ludus_gear::need::Need| [vec![self.label(&r.slot)], r.mains.iter().map(|m| self.stat_name(m)).collect()].concat();
            mine.map(|r| {
                let all = post(r);
                if all.len() > 1 { format!("{}: {}", all[0], all[1..].join(" o ")) } else { all.concat() }
            }).collect::<Vec<_>>().join("; ")
        };
        TipRow {
            sets: t.sets.clone(),
            place: t.place.as_ref().map(place_line),
            roles: t.roles.iter().map(|r| (r.clone(), self.role_name(r), posts(r))).collect(),
            mates: t.mates.iter().filter(|m| !t.roles.contains(m)).map(|m| self.role_name(m)).collect(),
            auto: t.place.as_ref().is_some_and(|p| p.play == ludus_gear::need::Play::Auto),
        }
    }
}

impl Panel {
    /// È cambiato qualcosa da cui dipende il consiglio.
    pub(crate) fn hunt_changed(&mut self) {
        self.hunts.want += 1;
    }

    /// Un gioco appena aperto: gli avvisi sono i suoi.
    pub(crate) fn hunt_opened(&mut self) {
        let noticed = self.game.as_ref().map(|g| g.data.noticed.clone());
        self.hunts = Hunts { want: self.hunts.want + 1, running: self.hunts.running, noticed, ..Default::default() };
    }

    /// Il consiglio da calcolare adesso, uno alla volta. Mentre si potenzia si aspetta la fine: cambierebbe a ogni passo.
    pub fn hunt_job(&mut self) -> Option<HuntJob> {
        let h = &self.hunts;
        if h.shown == Some(h.want) || h.running.is_some() || matches!(self.activity, Activity::Improving { .. }) {
            return None;
        }
        let game = self.game.clone()?;
        self.hunts.running = Some(h.want);
        Some(HuntJob { want: self.hunts.want, game })
    }

    /// Una risposta a una domanda già cambiata si butta, e si richiede.
    pub fn hunted(&mut self, Hunted { want, done }: Hunted) {
        self.hunts.running = None;
        let Some(game) = self.game.as_mut().filter(|_| want == self.hunts.want) else { return };
        self.hunts.shown = Some(want);
        let done = match done {
            Ok(done) => done,
            Err(error) => {
                game.counsel = Counsel::Failed(error);
                return;
            }
        };
        (game.counsel, game.needs, game.farm) = (Counsel::Ready(done.counsel), done.needs, done.farm);
        // Un elenco illeggibile non è vuoto: non si avvisa di nuovo di tutto, e non si sovrascrive.
        let Some(Loaded::Ready(_) | Loaded::Missing) = self.hunts.noticed else { return };
        let known = self.hunts.noticed.as_ref().and_then(Loaded::ready).cloned().unwrap_or_default();
        let rows = || game.needs.rows.iter().chain(&game.needs.aside);
        // Si dimentica una riga solo quando è sparita davvero: se rinasce si avvisa ancora.
        let mut next: Vec<NeedKey> = known.iter().filter(|k| done.unsure.contains(&k.role) || rows().any(|r| r.key == **k)).cloned().collect();
        for row in rows().filter(|r| !r.auto && !known.contains(&r.key)) {
            next.push(row.key.clone());
        }
        let fresh = game.needs.rows.iter().filter(|r| !r.auto && !known.contains(&r.key) && !self.hunts.calls.contains(&r.key)).map(|r| r.key.clone());
        self.hunts.calls.extend(fresh.collect::<Vec<_>>());
        self.hunts.next = Some(next).filter(|n| *n != known);
    }

    /// Il consiglio a schermo è di prima dell'ultimo cambio.
    pub fn hunt_stale(&self) -> bool {
        self.hunts.shown != Some(self.hunts.want)
    }

    /// Le righe nate da poco che Ludus non può fare da solo.
    pub fn calls(&self) -> Vec<&NeedRow> {
        self.game.iter().flat_map(|g| &g.needs.rows).filter(|r| !r.auto && self.hunts.calls.contains(&r.key)).collect()
    }

    /// L'avviso è sullo schermo: dal prossimo avvio non si ripete.
    pub fn calls_shown(&mut self, write: impl FnOnce(&str, &[NeedKey]) -> Result<(), String>) {
        let (Some(game), Some(next)) = (&self.game, self.hunts.next.take()) else { return };
        match write(&game.id, &next) {
            Ok(()) => self.hunts.noticed = Some(Loaded::Ready(next)),
            Err(error) => self.notice = Some(format!("{NOTICED} non salvato, gli avvisi si ripeteranno: {error}")),
        }
    }

    pub fn dismiss_calls(&mut self) {
        self.hunts.calls.clear();
    }

    /// L'ordine dei personaggi com'è adesso, con la bozza: (id, nome).
    pub fn role_order(&self) -> Vec<(String, String)> {
        let name = |id: &String| self.game.as_ref().map_or(id.clone(), |g| g.role_name(id));
        self.choices().role_order.iter().map(|id| (id.clone(), name(id))).collect()
    }

    /// Sale di un posto nell'ordine; chi non c'è entra in fondo.
    pub fn raise_role(&mut self, role: &str) {
        self.change(|c, _| {
            match c.role_order.iter().position(|r| r == role) {
                Some(n) => c.role_order.swap(n, n.saturating_sub(1)),
                None => c.role_order.push(role.to_owned()),
            }
            Ok(())
        });
    }

    pub fn lower_role(&mut self, role: &str) {
        self.change(|c, _| {
            if let Some(n) = c.role_order.iter().position(|r| r == role).filter(|n| n + 1 < c.role_order.len()) {
                c.role_order.swap(n, n + 1);
            }
            Ok(())
        });
    }

    /// Torna alla pari con chi non è ordinato.
    pub fn unrank_role(&mut self, role: &str) {
        self.change(|c, _| {
            c.role_order.retain(|r| r != role);
            Ok(())
        });
    }

    /// Mette da parte una riga, o la riprende.
    pub fn set_aside(&mut self, key: &NeedKey, on: bool) {
        self.change(|c, _| {
            c.set_aside.retain(|k| k != key);
            if on {
                c.set_aside.push(key.clone());
            }
            Ok(())
        });
    }

    /// La bozza la mette da parte, o la riprende.
    pub fn is_aside(&self, key: &NeedKey) -> bool {
        self.choices().set_aside.contains(key)
    }
}
