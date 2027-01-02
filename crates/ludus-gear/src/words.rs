//! Statistiche e numeri come li legge una persona: il nome che dà il gioco, l'unità, la virgola. Ogni testo che può finire in una
//! schermata passa di qui; l'identificativo interno non si mostra mai.

use crate::cost::Cost;
use crate::goal::Stats;
use crate::model::Sub;
use crate::profile::GameProfile;

/// «427.800».
pub fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let dot = |at: usize| at > 0 && (digits.len() - at).is_multiple_of(3);
    digits.chars().enumerate().flat_map(|(at, c)| dot(at).then_some('.').into_iter().chain([c])).collect()
}

/// Fino a `decimals` cifre dopo la virgola, senza zeri in fondo; le migliaia col punto.
pub fn decimal(v: f64, decimals: usize) -> String {
    let text = format!("{:.decimals$}", v.abs());
    let (whole, rest) = text.split_once('.').unwrap_or((&text, ""));
    let whole = grouped(whole.parse().unwrap_or(0));
    let (sign, rest) = (if v < 0.0 { "-" } else { "" }, rest.trim_end_matches('0'));
    if rest.is_empty() { format!("{sign}{whole}") } else { format!("{sign}{whole},{rest}") }
}

/// Una probabilità fra 0 e 1: «37,2 %».
pub fn percent(chance: f64) -> String {
    format!("{} %", decimal(chance * 100.0, 1))
}

impl GameProfile {
    /// Il nome di una statistica nel gioco. Il segno % c'è solo dove due statistiche hanno lo stesso nome (ATK e ATK %).
    pub fn stat(&self, id: &str) -> String {
        let Some(s) = self.stats.iter().find(|s| s.id == id) else { return self.label(id).to_owned() };
        let Some(name) = s.names.first() else { return id.to_owned() };
        let twin = self.stats.iter().any(|o| o.id != s.id && o.names.first() == Some(name));
        if s.percent && twin { format!("{name} %") } else { name.clone() }
    }

    fn percent(&self, stat: &str) -> bool {
        self.stats.iter().any(|s| s.id == stat && s.percent)
    }

    /// Un valore come lo mostra la scheda: «6,3 %», «2.357».
    pub fn amount(&self, stat: &str, v: f64) -> String {
        if self.percent(stat) { format!("{} %", decimal(v, 1)) } else { decimal(v, 0) }
    }

    /// Quanto manca, in piccolo: «6,3 % di Crit. Rate», mai «0 %».
    pub fn gap(&self, stat: &str, off: f64) -> String {
        let least = if self.percent(stat) { 0.1 } else { 1.0 };
        let less = if off < least { "meno di " } else { "" };
        format!("{less}{} di {}", self.amount(stat, off.max(least)), self.stat(stat))
    }

    /// Ciò che si somma: «ATK +12 %, Crit. Rate +8 %».
    pub fn gives(&self, stats: &Stats) -> String {
        let name = |id: &String| self.stats.iter().find(|s| s.id == *id).and_then(|s| s.names.first()).map_or_else(|| id.clone(), String::clone);
        stats.iter().map(|(s, v)| format!("{} +{}", name(s), self.amount(s, *v))).collect::<Vec<_>>().join(", ")
    }

    /// «Shell Credit 1.200, Esperienza Echo 500».
    pub fn bill(&self, cost: &Cost) -> String {
        if cost.is_empty() {
            return "niente".into();
        }
        cost.iter().map(|(k, v)| format!("{} {}", self.label(k), grouped(*v))).collect::<Vec<_>>().join(", ")
    }

    pub(crate) fn lines(&self, subs: &[Sub]) -> String {
        if subs.is_empty() {
            return "senza secondarie".into();
        }
        subs.iter().map(|s| format!("{} {}", self.stat(&s.stat), self.amount(&s.stat, s.value))).collect::<Vec<_>>().join(", ")
    }
}
