//! Come si leggono statistiche, quantità e spese.

use ludus_gear::GameProfile;
use ludus_gear::words::{decimal, percent};

fn wuwa() -> GameProfile {
    GameProfile::parse(include_str!("../../../../games/wuwa/profile.json")).unwrap()
}

#[test]
fn a_gap_has_the_name_of_the_game_and_its_unit() {
    let p = wuwa();
    assert_eq!(p.gap("crit_rate", 6.3), "6,3 % di Crit. Rate");
    assert_eq!(p.gap("crit_rate", 0.02), "meno di 0,1 % di Crit. Rate", "mai «manca 0 %»");
    assert_eq!(p.gap("atk", 1234.4), "1.234 di ATK");
    assert_eq!(p.gap("atk", 0.3), "meno di 1 di ATK");
}

#[test]
fn two_statistics_with_one_name_are_told_apart() {
    let p = wuwa();
    assert_eq!((p.stat("atk"), p.stat("atk_pct"), p.stat("crit_rate")), ("ATK".into(), "ATK %".into(), "Crit. Rate".into()));
}

#[test]
fn numbers_and_costs_read_in_italian() {
    assert_eq!((decimal(-1234.5, 1), decimal(3.0, 2), percent(0.372)), ("-1.234,5".into(), "3".into(), "37,2 %".into()));
    assert_eq!(wuwa().bill(&[("shell_credit".to_owned(), 1200), ("echo_exp".to_owned(), 500)].into()), "Esperienza Echo 500, Shell Credit 1.200");
    assert_eq!(wuwa().bill(&Default::default()), "niente");
}

/// I testi del potenziamento dal vivo non si provocano tutti con dati finti: qui si guardano i sorgenti. Restano fuori i controlli dei
/// profili, che li legge chi scrive un profilo.
#[test]
fn no_message_is_written_with_an_internal_name() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut bad = Vec::new();
    for file in std::fs::read_dir(src).unwrap().map(|f| f.unwrap().path()).filter(|f| f.extension().is_some_and(|e| e == "rs")) {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        if ["profile.rs", "build.rs", "luck.rs"].contains(&name.as_str()) {
            continue;
        }
        for (n, line) in std::fs::read_to_string(&file).unwrap().lines().enumerate().filter(|(_, l)| l.contains("format!(\"") && !l.contains("seen.insert(")) {
            let raw = ["{stat", "{main", "{slot", "{role_id", "{axis", ":?}"].iter().any(|p| line.contains(p));
            if raw {
                bad.push(format!("{name}:{}: {}", n + 1, line.trim()));
            }
        }
    }
    assert!(bad.is_empty(), "passare da `words`:\n{}", bad.join("\n"));
}
