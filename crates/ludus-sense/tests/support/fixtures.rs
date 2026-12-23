//! Unico punto da cui i test di `ludus-sense` leggono le immagini di `fixtures/`, incluso sia dai test della
//! libreria sia da `tests/it`. Le immagini sono schermate vere della PS5 e stanno fuori da git (`.gitignore`):
//! in un clone pulito mancano e la prova che le usa non gira. Con `LUDUS_REQUIRE_FIXTURES=1` la mancanza è un errore.

use std::path::{Path, PathBuf};

use image::GrayImage;
use ludus_sense::screens::load_fixtures;

pub const REQUIRE: &str = "LUDUS_REQUIRE_FIXTURES";

/// Cartelle il cui INDEX.json (tracciato) elenca le immagini.
pub const INDEXED: &[&str] = &["frames", "unknown"];

/// Immagini usate per nome, fuori dagli indici.
pub const LOOSE: &[&str] = &[
    "titolo/rete_stato_connessione",
    "effect/kbd-lt-a", "effect/kbd-lt-b", "effect/kbd-rt-a", "effect/kbd-rt-b",
    "effect/kbd-left-a", "effect/kbd-left-b", "effect/kbd-left-c",
    "effect/lista-scorre-a", "effect/lista-scorre-b", "effect/lista-scorre-c", "effect/lista-scorre-d",
    "effect/bordo-a13-prima", "effect/bordo-a13-dopo", "effect/bordo-a14-prima", "effect/bordo-a14-dopo",
    "effect/bordo-a15-prima", "effect/bordo-a15-dopo", "effect/bordo-a16-prima", "effect/bordo-a16-dopo",
    "effect/bordo-a17-prima", "effect/bordo-a17-dopo", "effect/bordo-a18-prima", "effect/bordo-a18-dopo",
    "effect/bordo-a19-prima", "effect/bordo-a19-dopo", "effect/bordo-a20-prima", "effect/bordo-a20-dopo",
    "effect/bordo-b35-prima", "effect/bordo-b35-dopo",
    "effect/scheda-rt-prima", "effect/scheda-rt-dopo", "effect/scheda-dn-prima", "effect/scheda-dn-dopo",
    "effect/widget-bordo-prima", "effect/widget-bordo-dopo",
    "effect/arrivo-catture-prima", "effect/arrivo-catture-dopo",
];

pub fn required() -> bool {
    // ermetico: dichiarata in `[ermetici] env` di tachys.toml, quindi in chiave
    std::env::var_os(REQUIRE).is_some_and(|v| !v.is_empty() && v != "0")
}

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

/// Immagini di una cartella indicizzata, relative a `fixtures/`. L'indice è tracciato: se non si legge è un errore.
pub fn listed(dir: &str) -> Vec<String> {
    let index = root().join(dir).join("INDEX.json");
    let text = std::fs::read(&index).unwrap_or_else(|e| panic!("{}: {e}", index.display()));
    let json: serde_json::Value = serde_json::from_slice(&text).unwrap_or_else(|e| panic!("{}: {e}", index.display()));
    let frames = json["frame"].as_array().unwrap_or_else(|| panic!("{}: manca «frame»", index.display()));
    frames.iter().map(|f| format!("{dir}/{}", f["file"].as_str().expect("campo «file»"))).collect()
}

/// `false` se il file non c'è (errore con [`REQUIRE`]); un file che non si può nemmeno cercare è sempre un errore.
fn present(rel: &str) -> bool {
    let there = root().join(rel).try_exists().unwrap_or_else(|e| panic!("fixtures/{rel}: {e}"));
    assert!(there || !required(), "fixtures/{rel} manca e {REQUIRE} la dichiara obbligatoria");
    there
}

/// L'immagine `fixtures/<name>.png` in grigio, `None` se manca.
pub fn gray(name: &str) -> Option<GrayImage> {
    let rel = format!("{name}.png");
    assert!(
        LOOSE.contains(&name) || INDEXED.iter().any(|d| name.starts_with(&format!("{d}/")) && listed(d).contains(&rel)),
        "{rel} non è dichiarata né in un INDEX.json né in LOOSE"
    );
    present(&rel).then(|| image::open(root().join(&rel)).unwrap_or_else(|e| panic!("fixtures/{rel}: {e}")).to_luma8())
}

/// I frame etichettati di `fixtures/<dir>`, `None` se ne manca anche uno.
pub fn set(dir: &str) -> Option<Vec<(String, GrayImage)>> {
    listed(dir)
        .iter()
        .all(|rel| present(rel))
        .then(|| load_fixtures(&root().join(dir)).unwrap_or_else(|| panic!("fixtures/{dir}: frame illeggibili")))
}
