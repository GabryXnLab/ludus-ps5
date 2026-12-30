//! `ludus-tour <gioco> [nome…]`: legge dal gioco i personaggi (tutti, o quelli nominati) senza finestra.
//! `ludus-tour <gioco> --riprendi`: finisce un giro interrotto, senza rileggere chi c'è già.
//! `ludus-tour <gioco> --lista <nome> <slot…>`: dalla lista del gioco, i pezzi che servirebbero a quel personaggio.
//! `ludus-tour <gioco> --libreria <nome> <set> <slot…>`: tutti i pezzi di un set, entrando nella lista da quel personaggio.
//! `ludus-tour <gioco> --volute <set>`: chi vuole quali principali di quel set.
//! `ludus-tour <gioco> --classifica`: il verdetto sui pezzi liberi mai potenziati, senza toccare il gioco.
//! `ludus-tour <gioco> --etichetta <nome> <set> <slot> [--applica] [--al-massimo N]`: blocco o scarto ai pezzi mai potenziati di
//! un set. Senza `--applica` legge e dice cosa farebbe; `N` conta i pezzi, e una pila vale quanti ne contiene.
//! Aggiorna `inventory.json` e scrive `reading.json` accanto, con ogni dubbio.

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(game) = args.next().filter(|g| !g.starts_with('-')) else {
        eprintln!("uso: ludus-tour <gioco> [nome…]   (LUDUS_GAMES = cartella games/)");
        return ExitCode::from(2);
    };
    let wanted: Vec<String> = args.collect();
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let games = std::env::var_os("LUDUS_GAMES").map_or_else(|| PathBuf::from("games"), PathBuf::from);
    let data = std::env::var_os("XDG_DATA_HOME").map_or_else(|| home.join(".local/share"), PathBuf::from).join("ludus/games");
    let files = ludus_tour::Files { games: games.join(&game), data: data.join(&game) };
    if wanted.first().is_some_and(|w| w == "--classifica") {
        return match files.classify() {
            Ok(all) => {
                for (gear, label, roles) in all {
                    let pile = gear.pile.map_or("?".into(), |n| n.to_string());
                    println!("{label:?}\t{}\t{}\t{}\t{}\t×{pile}\t{}", gear.slot, gear.set, gear.main, gear.name, roles.join(", "));
                }
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        };
    }
    let words: Vec<&str> = wanted.iter().map(String::as_str).collect();
    if let ["--volute", set] = words.as_slice() {
        return match files.wants_of(set) {
            Ok(all) => {
                all.iter().for_each(|(slot, main, roles)| println!("{slot}\t{main}\t{}", roles.join(", ")));
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        };
    }
    if let ["--etichetta", rest @ ..] = words.as_slice() {
        let Some((role, ask, apply, most)) = tagging(rest) else {
            eprintln!("uso: ludus-tour <gioco> --etichetta <nome> <set> <slot> [--applica] [--al-massimo N]");
            return ExitCode::from(2);
        };
        let end = files.tag_live(role, &ask, apply, most, &mut |t| {
            let (g, pile) = (&t.gear, t.gear.pile.map_or("?".into(), |n| n.to_string()));
            println!("{:?}\t{}\t{}\t{}\t{}\t×{pile}\t{:?}", t.label, g.slot, g.set, g.main, g.name, t.outcome);
        });
        return end.map_or_else(
            |error| {
                eprintln!("{error}");
                ExitCode::FAILURE
            },
            |()| ExitCode::SUCCESS,
        );
    }
    let mut print = |stock: &ludus_tour::Stock| println!("{}", serde_json::to_string(stock).unwrap_or_default());
    let end = match words.as_slice() {
        ["--lista", role, slots @ ..] => Some(files.stock_live(role, &slots.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>(), &mut print)),
        ["--libreria", role, set, slots @ ..] => {
            let ask = |slot: &&str| ludus_tour::Ask { slot: (*slot).to_owned(), set: (*set).to_owned(), mains: vec![], subs: vec![] };
            Some(files.asks_live(role, &slots.iter().map(ask).collect::<Vec<_>>(), &mut print))
        }
        _ => None,
    };
    if let Some(end) = end {
        return end.map_or_else(
            |error| {
                eprintln!("{error}");
                ExitCode::FAILURE
            },
            |()| ExitCode::SUCCESS,
        );
    }
    let resume = words == ["--riprendi"];
    let end = files.read_live(if resume { &[] } else { &wanted }, resume, &mut |report, _| {
        println!("{}", serde_json::to_string(report).unwrap_or_default());
    });
    match end {
        Ok(reading) => {
            eprintln!("{} personaggi in {:.1} s, {} dubbi, nomi sconosciuti {:?}", reading.roles.len(), reading.seconds, reading.doubts(), reading.skipped);
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// Un'opzione sconosciuta o a metà è un errore: qui un refuso non deve diventare «senza tetto».
fn tagging<'a>(words: &[&'a str]) -> Option<(&'a str, ludus_tour::Ask, bool, u32)> {
    let [role, set, slot, options @ ..] = words else { return None };
    let (mut apply, mut most, mut options) = (false, u32::MAX, options.iter());
    while let Some(option) = options.next() {
        match *option {
            "--applica" => apply = true,
            "--al-massimo" => most = options.next()?.parse().ok()?,
            _ => return None,
        }
    }
    let names = [role, set, slot].iter().all(|w| !w.starts_with('-'));
    names.then(|| (*role, ludus_tour::Ask { slot: (*slot).to_owned(), set: (*set).to_owned(), mains: vec![], subs: vec![] }, apply, most))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typo_never_applies_without_a_limit() {
        let base = ["Ann", "Some Set", "cost3"];
        let with = |more: &[&'static str]| tagging(&[&base, more].concat()).map(|t| (t.2, t.3));
        assert_eq!(with(&[]), Some((false, u32::MAX)));
        assert_eq!(with(&["--applica", "--al-massimo", "1"]), Some((true, 1)));
        for bad in [&["--applica", "--al-massimo"][..], &["--al-massimo", "uno"], &["--applica", "--massimo", "1"], &["cost1"]] {
            assert_eq!(with(bad), None, "{bad:?}");
        }
        assert!(tagging(&["Ann", "Some Set", "--applica"]).is_none());
    }
}
