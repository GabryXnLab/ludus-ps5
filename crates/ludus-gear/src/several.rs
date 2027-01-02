//! Più personaggi con gli stessi pezzi e le stesse risorse: si decide in ordine di priorità, e ciò che tocca a uno non va a un altro.

use std::collections::BTreeSet;

use crate::catalog::Catalog;
use crate::cost::Cost;
use crate::improve::{apply, most, unread, Judge, Move, Order, Others, Plan};
use crate::limits::Bill;
use crate::model::{Gear, Inventory, RoleGuide};
use crate::profile::GameProfile;
use crate::upgrade::{reachable, Limits};

/// Quanto insistere: non si cerca il pezzo perfetto.
#[derive(Clone, Debug, PartialEq)]
pub struct Care {
    /// Un pezzo basta se vale quanto uno nuovo riesce a valere con questa probabilità. 0,25 = per far meglio ne servirebbero in media più di 4.
    pub luck: f64,
    /// Quanti pezzi provare al più per ogni posto.
    pub per_post: usize,
    /// Sotto questo guadagno medio, in punti del pezzo, non vale la spesa.
    pub min_gain: f64,
}

impl Default for Care {
    fn default() -> Self {
        Self { luck: 0.25, per_post: 3, min_gain: 2.0 }
    }
}

/// La parte di un personaggio nel piano comune.
#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    pub role: String,
    /// Assente = non si può proporre niente: perché.
    pub plan: Result<(Plan, Order), String>,
    /// Gli scambi che si fanno subito, senza potenziare niente.
    pub moves: Vec<Move>,
}

/// Il piano di tutti, nell'ordine di `roles`. `limits.budget` e `limits.levelings` sono il totale comune; pezzi massimi e probabilità minima valgono a testa.
///
/// Ognuno ha una parte uguale di ciò che resta del totale, e ciò che non gli serve passa ai seguenti. I pezzi proposti a uno, da
/// potenziare o da indossare, per gli altri non ci sono; quelli che uno lascia tornano liberi per chi viene dopo. Chi è nell'elenco
/// non cede niente a un altro dell'elenco; chi ne è fuori solo se `others` lo permette.
pub fn several(profile: &GameProfile, catalog: &Catalog, inventory: &Inventory, roles: &[String], limits: &Limits, others: &Others, care: &Care) -> Vec<Turn> {
    let mut world = inventory.clone();
    let (mut left, mut whole) = (limits.budget.clone(), limits.levelings);
    let spare: BTreeSet<String> = others.spare.iter().chain(roles).cloned().collect();
    let others = Others { take: others.take, spare };
    let mut out: Vec<Turn> = Vec::new();
    for (n, role) in roles.iter().enumerate() {
        let share: Cost = left.iter().map(|(k, v)| (k.clone(), v / (roles.len() - n) as u64)).collect();
        // Per eccesso: con 3 livellamenti fra 5, a 0,6 l'uno nessuno finirebbe un pezzo.
        let levelings = whole.map(|w| (w / (roles.len() - n) as f64).ceil().min(w));
        let limits = Limits { budget: share, levelings, ..limits.clone() };
        let plan = one(profile, catalog, &world, role, &limits, &others, care);
        let mut moves = Vec::new();
        if let Ok((plan, order)) = &plan {
            if let Some(guide) = guide(catalog, role) {
                let judge = Judge { profile, catalog, guide };
                moves = judge.outfit(order, &world);
                moves.iter().for_each(|m| apply(&mut world, m));
            }
            for g in world.gear.iter_mut().filter(|g| g.equipped_by.is_none() && order.only.as_ref().is_some_and(|o| o.contains(&g.id))) {
                g.equipped_by = Some(role.clone());
            }
            let most = most(&plan.tries, &order.limits);
            whole = whole.map(|w| (w - most.levelings).max(0.0));
            for (k, v) in &most.cost {
                left.entry(k.clone()).and_modify(|l| *l = l.saturating_sub(*v));
            }
        }
        out.push(Turn { role: role.clone(), plan, moves });
    }
    out
}

/// La prima guida di un personaggio: quella in uso.
pub fn guide<'a>(catalog: &'a Catalog, role: &str) -> Option<&'a RoleGuide> {
    catalog.guides.iter().find(|g| g.role == role)
}

fn one(profile: &GameProfile, catalog: &Catalog, world: &Inventory, role: &str, limits: &Limits, others: &Others, care: &Care) -> Result<(Plan, Order), String> {
    if unread(profile, world, role) {
        return Err("non tutti i pezzi che indossa sono stati letti".into());
    }
    let guide = guide(catalog, role).ok_or("non c'è una guida")?;
    let judge = Judge { profile, catalog, guide };
    let no_posts = "i pezzi che indossa stanno in posti che la build non prevede";
    let set = judge.posts(world).ok_or(no_posts)?.into_iter().next().map(|p| p.set).unwrap_or_default();
    let limits = &Limits { enough: enough(profile, guide, &set, care.luck), ..limits.clone() };
    let mut plan = judge.plan(world, limits, others).ok_or(no_posts)?;
    // Solo i pezzi che la sua parte può finire, e non più di quanti se ne possono toccare: gli altri servono a chi viene dopo.
    plan.tries.retain(|t| limits.allows(&Bill::default(), &Bill::default(), &t.bill()));
    let mut tried = vec![0; plan.posts.len()];
    plan.tries.retain(|t| {
        let good = t.gain >= care.min_gain && tried[t.post] < care.per_post;
        tried[t.post] += usize::from(good);
        good
    });
    plan.tries.truncate(limits.max_pieces);
    plan.most = most(&plan.tries, limits).cost;
    let order = plan.order(&profile.id, guide, limits, false);
    Ok((plan, order))
}

/// Il punteggio da cui un pezzo basta a questo personaggio: quello che uno nuovo, di `set` e con la principale giusta, supera con probabilità `luck`.
pub fn enough(profile: &GameProfile, guide: &RoleGuide, set: &str, luck: f64) -> Option<f64> {
    let rarity = profile.rarities.iter().max_by_key(|r| r.id)?;
    let new = |slot: &String, main: &String| Gear {
        id: String::new(),
        name: String::new(),
        set: set.to_owned(),
        slot: slot.clone(),
        rarity: rarity.id,
        level: 0,
        main: main.clone(),
        subs: Vec::new(),
        locked: None,
        discarded: None,
        equipped_by: None,
        pile: None,
    };
    // Il posto più facile fa da misura per tutti: la differenza fra i posti è solo la principale.
    let all = guide.mains.iter().filter_map(|(slot, mains)| Some(reachable(profile, guide, &new(slot, mains.first()?), luck)));
    all.reduce(f64::max)
}
