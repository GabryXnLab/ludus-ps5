//! Un testo della finestra non mostra mai l'identificativo interno di una statistica, di un posto o di una risorsa. Qui ogni
//! identificativo porta un segno che nessun nome ha: se compare dentro una frase, chi l'ha scritta ha saltato [`ludus_gear::words`].

use std::collections::BTreeSet;
use std::path::Path;

use ludus_gear::GameProfile;
use ludus_gear::choices::Value as Choice;
use ludus_panel::Panel;
use serde_json::Value;

use super::wanted::Home;

const MARK: char = '§';
/// Gli stessi nomi sono anche campi dei file.
const FIELDS: [&str; 1] = ["energy"];

fn read(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn mark(v: &mut Value, ids: &BTreeSet<String>) {
    let with = |s: &str| if ids.contains(s) { format!("{MARK}{s}{MARK}") } else { s.to_owned() };
    match v {
        Value::String(s) => *s = with(s),
        Value::Array(all) => all.iter_mut().for_each(|v| mark(v, ids)),
        Value::Object(map) => {
            *map = std::mem::take(map).into_iter().map(|(k, mut v)| {
                mark(&mut v, ids);
                (with(&k), v)
            }).collect();
        }
        _ => {}
    }
}

/// Segna tutti gli identificativi del gioco in tutti i suoi file.
fn marked(game: &'static str) -> Home {
    let home = Home::new(game);
    let profile = GameProfile::parse(&std::fs::read_to_string(home.paths.games.join(game).join("profile.json")).unwrap()).unwrap();
    let costs = profile.rarities.iter().flat_map(|r| r.cost_from(0).into_keys());
    let mut ids: BTreeSet<String> = profile.stats.iter().map(|s| s.id.clone()).chain(profile.slots.iter().map(|s| s.id.clone())).chain(costs).collect();
    FIELDS.iter().for_each(|f| _ = ids.remove(*f));
    for dir in [&home.paths.games, &home.paths.data] {
        for file in std::fs::read_dir(dir.join(game)).unwrap().map(|f| f.unwrap().path()).filter(|f| f.is_file()) {
            let mut v = read(&file);
            mark(&mut v, &ids);
            std::fs::write(&file, v.to_string()).unwrap();
        }
    }
    home
}

/// Tutto ciò che la finestra mostra del personaggio «a» e di cosa farmare.
fn shown(home: &Home) -> Vec<String> {
    let mut panel = Panel::default();
    panel.open(home.game, home.paths.load(home.game));
    panel.select(Some("a"));
    panel.open_aims("a");
    if let Some(job) = panel.aim_job() {
        panel.aimed(job.run());
    }
    if let Some(job) = panel.hunt_job() {
        panel.hunted(job.run());
    }
    let game = panel.game.as_ref().unwrap();
    vec![format!("{:?}", panel.notice), format!("{:?}", panel.aims()), format!("{:?}", game.counsel), format!("{:?}", game.needs), format!("{:?}", game.farm), format!("{:?}", panel.sheet())]
}

/// Le frasi con un identificativo dentro. Da solo è il campo che lo porta, e non un testo, salvo dove il campo è un nome.
fn leaks(all: &[String]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for text in all {
        let parts: Vec<&str> = text.split('"').collect();
        for (before, inside) in parts.iter().zip(&parts[1..]).step_by(2) {
            let alone = inside.starts_with(MARK) && inside.ends_with(MARK) && inside.matches(MARK).count() == 2;
            let name = ["name: ", "text: ", "title: "].iter().any(|f| before.ends_with(f));
            if inside.contains(MARK) && (!alone || name) {
                out.insert((*inside).to_owned());
            }
        }
    }
    out
}

/// I percorsi di ciò che si può togliere, fino a `depth` livelli; negli ultimi due, dove i fratelli sono tanti e uguali, i primi `few`.
fn places(v: &Value, at: &str, depth: usize, few: usize, out: &mut Vec<String>) {
    let Value::Object(map) = v else { return };
    for (k, v) in map.iter().take(if depth > 2 { usize::MAX } else { few }) {
        let here = format!("{at}/{k}");
        if depth > 1 {
            places(v, &here, depth - 1, few, out);
        }
        out.push(here);
    }
}

fn cut(v: &mut Value, path: &str) {
    let (parent, key) = path.rsplit_once('/').unwrap();
    v.pointer_mut(parent).unwrap().as_object_mut().unwrap().remove(key);
}

/// Con i dati interi, poi senza un pezzo per volta: i motivi di un «non lo so» sono testi anche loro.
fn no_internal_name(game: &'static str) {
    let home = marked(game);
    let data = home.paths.data.join(game);
    let mut bad = leaks(&shown(&home));
    let mut told = BTreeSet::new();
    for (file, root, depth, few) in [("totals.json", "/a/shown", 2, usize::MAX), ("totals.json", "", 1, 1), ("catalog.json", "/bases", 4, 2)] {
        let (path, whole) = (data.join(file), read(&data.join(file)));
        let mut all = Vec::new();
        places(whole.pointer(root).unwrap(), root, depth, few, &mut all);
        for at in all {
            let mut less = whole.clone();
            cut(&mut less, &at);
            // Il totale letto coprirebbe ciò che manca al catalogo.
            let seen = (file == "catalog.json").then(|| std::fs::read(data.join("totals.json")).unwrap());
            for read in if seen.is_some() { vec![true, false] } else { vec![true] } {
                std::fs::write(&path, less.to_string()).unwrap();
                if !read {
                    std::fs::write(data.join("totals.json"), "{}").unwrap();
                }
                let all = shown(&home);
                bad.extend(leaks(&all));
                told.extend(all);
                if let Some(seen) = &seen {
                    std::fs::write(data.join("totals.json"), seen).unwrap();
                }
            }
        }
        std::fs::write(&path, whole.to_string()).unwrap();
    }
    assert!(bad.is_empty(), "{game}: {bad:#?}");
    // La prova vale se i motivi si sono visti davvero.
    for why in ["valore della principale", "nel totale manca"] {
        assert!(told.iter().any(|t| t.contains(why)), "{game}: nessuno ha detto «{why}»");
    }
}

#[test]
fn no_text_of_wuthering_waves_shows_an_internal_name() {
    no_internal_name("wuwa");
}

#[test]
fn no_text_of_star_rail_shows_an_internal_name() {
    no_internal_name("hsr");
}

#[test]
fn no_text_of_zenless_shows_an_internal_name() {
    no_internal_name("zzz");
}

#[test]
fn a_refused_choice_says_why_without_the_internal_name() {
    let home = marked("wuwa");
    let mut panel = Panel::default();
    panel.open("wuwa", home.paths.load("wuwa"));
    panel.select(Some("a"));
    for choice in [Choice::Weight("§atk§".into(), 2.0), Choice::Floor("§atk§".into(), Some(-1.0)), Choice::Mains("§cost1§".into(), Vec::new())] {
        panel.set(choice);
        let notice = panel.notice.take().expect("andava rifiutata");
        assert!(!format!("{notice:?}").contains(MARK), "{notice:?}");
    }
}
