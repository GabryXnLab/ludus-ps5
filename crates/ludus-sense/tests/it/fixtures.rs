//! Dichiara quante immagini di `fixtures/` mancano: senza, le prove sui frame veri non girano.

use std::io::Write;

use crate::support::{listed, root, INDEXED, LOOSE, REQUIRE};

#[test]
fn inventario_delle_fixtures() {
    let all: Vec<String> =
        INDEXED.iter().flat_map(|d| listed(d)).chain(LOOSE.iter().map(|n| format!("{n}.png"))).collect();
    let missing: Vec<&String> = all.iter().filter(|rel| !root().join(rel).exists()).collect();
    if missing.is_empty() {
        return;
    }
    let text = format!(
        "ludus-sense: mancano {} fixture su {}: le prove sui frame veri non girano ({REQUIRE}=1 le rende obbligatorie)",
        missing.len(),
        all.len()
    );
    assert!(!crate::support::required(), "{text}\n{missing:#?}");
    // Scrittura diretta: libtest cattura `eprintln!` dei test verdi, questa riga si deve vedere.
    let _ = writeln!(std::io::stderr(), "{text}");
}
