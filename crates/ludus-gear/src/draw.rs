//! Le estrazioni delle secondarie, con le regole e le probabilità del profilo: una sola per chi stima il futuro di un pezzo
//! ([`crate::upgrade`]) e per chi ne giudica il passato ([`crate::luck`]).

use crate::profile::{GameProfile, Growth, Rarity};

/// Ciò che può uscire su un pezzo di una rarità e una principale.
pub(crate) struct Pool<'a> {
    /// Per ogni secondaria del profilo: peso d'uscita (zero = qui non può uscire) e tiri di questa rarità.
    stats: Vec<(f64, &'a [(f64, f64)])>,
    max_subs: usize,
    boosts: bool,
}

impl<'a> Pool<'a> {
    pub fn new(profile: &'a GameProfile, rarity: &'a Rarity, main: &str) -> Self {
        let stat = |d: &'a crate::profile::SubDef| {
            let banned = profile.main_excludes_sub && d.stat == main;
            (if banned { 0.0 } else { d.weight }, rarity.tiers.get(&d.stat).unwrap_or(&d.tiers).as_slice())
        };
        Self { stats: profile.subs.iter().map(stat).collect(), max_subs: rarity.max_subs, boosts: profile.growth == Growth::RevealThenBoost }
    }

    /// Un passo di crescita: una secondaria nuova finché c'è posto, poi una delle presenti dove il gioco le fa salire.
    /// (indice nel profilo, valore in più); `None` = a questo passo non succede niente.
    pub fn step(&self, rng: &mut Rng, subs: &mut Vec<usize>) -> Option<(usize, f64)> {
        let i = if subs.len() < self.max_subs {
            let i = rng.pick(self.stats.len(), |i| if subs.contains(&i) { 0.0 } else { self.stats[i].0 });
            subs.push(i);
            i
        } else if self.boosts && !subs.is_empty() {
            subs[rng.pick(subs.len(), |_| 1.0)]
        } else {
            return None;
        };
        let tiers = self.stats[i].1;
        Some((i, tiers[rng.pick(tiers.len(), |t| tiers[t].1)].0))
    }
}

/// splitmix64: basta per una stima e non aggiunge dipendenze.
pub(crate) struct Rng(pub u64);

impl Rng {
    pub fn unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Un indice fra `0..n` con probabilità proporzionale a `weight`; quelli a peso zero non escono mai.
    pub fn pick(&mut self, n: usize, weight: impl Fn(usize) -> f64) -> usize {
        let mut x = self.unit() * (0..n).map(&weight).sum::<f64>();
        let mut last = 0;
        for i in (0..n).filter(|i| weight(*i) > 0.0) {
            last = i;
            x -= weight(i);
            if x < 0.0 {
                break;
            }
        }
        last
    }
}
