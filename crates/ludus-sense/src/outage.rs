//! Una riga di log per guasto di una sorgente, non una per tentativo: senza stream le sorgenti ripartono due volte al
//! secondo per ore, e il giornale perdeva tutto il resto.

/// L'ultimo guasto scritto: dati letti fino ad allora e motivo.
#[derive(Default)]
pub(crate) struct Outage(Option<(u64, String)>);

impl Outage {
    /// Vero se il guasto è nuovo: la sorgente aveva ripreso a leggere (`read` è cambiato) o il motivo è un altro.
    pub(crate) fn is_new(&mut self, read: u64, why: &str) -> bool {
        let now = (read, why.to_owned());
        let new = self.0.as_ref() != Some(&now);
        self.0 = Some(now);
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outage_is_written_once_until_data_flows_or_the_reason_changes() {
        let mut outage = Outage::default();
        assert!(outage.is_new(0, "vuoto"), "il primo guasto si scrive");
        assert!((0..100).all(|_| !outage.is_new(0, "vuoto")), "lo stesso guasto non si riscrive");
        assert!(outage.is_new(0, "comando assente"));
        assert!(outage.is_new(7, "comando assente"), "dopo una ripresa è un guasto nuovo");
        assert!(!outage.is_new(7, "comando assente"));
    }
}
