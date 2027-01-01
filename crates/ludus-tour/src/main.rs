//! `ludus-tour <gioco> [nome…]`: legge dal gioco i personaggi (tutti, o quelli nominati) senza finestra.
//! `ludus-tour <gioco> --riprendi`: finisce un giro interrotto, senza rileggere chi c'è già.
//! `ludus-tour <gioco> --lista <nome> <slot…>`: dalla lista del gioco, i pezzi che servirebbero a quel personaggio.
//! `ludus-tour <gioco> --libreria <nome> <set> <slot…>`: tutti i pezzi di un set, entrando nella lista da quel personaggio.
//! `ludus-tour <gioco> --volute <set>`: chi vuole quali principali di quel set.
//! `ludus-tour <gioco> --classifica`: il verdetto sui pezzi liberi mai potenziati, senza toccare il gioco.
//! `ludus-tour <gioco> --etichetta <nome> (<set> <slot> | tutti) [--applica] [--al-massimo N]`: blocco o scarto ai pezzi mai potenziati di
//! un set; con `tutti` al posto di set e slot, in ogni lista dove l'inventario dice che c'è da cambiare. Senza `--applica` legge e dice cosa farebbe; `N` conta i pezzi, e una pila vale quanti ne contiene.
//! `ludus-tour <gioco> --riordina <pagina> [--togli-dubbi | --solo-tenuti] [--applica] [--al-massimo N]`: le stesse etichette dall'inventario, in un giro solo, sui pezzi già fotografati e letti;
//! `--togli-dubbi` toglie anche lo scarto a quelli che non è sicuro non servano. I pezzi di `kept.json` restano senza etichetta; `--solo-tenuti` toglie lo scarto a quelli e non tocca altro.
//! `ludus-tour <gioco> --piani`: i piani automatici del gioco da impostare, e cosa resta a Ludus. Solo un calcolo.
//! `ludus-tour <gioco> --compila-piano <set>`: apre l'editor del gioco e segna il piano calcolato, senza salvare. `--salva-piani [set…]`: compila,
//! attiva e salva quelli non ancora attivi.
//! `ludus-tour <gioco> --piani-del-gioco`: i set di Echo Management, quanti pezzi se ne hanno e lo scarto automatico, letti dal gioco.
//! `ludus-tour <gioco> --inventario [pagina…] [--rifai]`: fotografa ogni pezzo dell'inventario; una pagina finita non si rifà.
//! `ludus-tour <gioco> --leggi-foto [lettori] [--rifai]`: legge quelle foto (le nuove e le dubbie) senza toccare il gioco e scrive `shelf.json`.
//! `ludus-tour <gioco> --unisci-inventario`: porta `shelf.json` in `inventory.json`.
//! `ludus-tour <gioco> --personaggi [quanti]`: fotografa le schede di tutti i personaggi (o dei primi, per prova, in `album-prova/`). `--leggi-personaggi [lettori]`: legge quelle foto.
//! `ludus-tour <gioco> --proposte`: l'equipaggiamento migliore per ogni personaggio coi pezzi salvati. Non tocca il gioco né i file.
//! `ludus-tour <gioco> --divari`: le secondarie che per una fonte sono fra le prime e per l'altra non contano. Da guardare a ogni catalogo nuovo.
//! `ludus-tour <gioco> --farm`: dove cercare i pezzi che mancano e con quale squadra. Anche questo è solo un calcolo.
//! `ludus-tour <gioco> --squadre`: le squadre migliori coi posseduti, una per debolezza, da `teams.json` (`ludus.gear_teams`).
//! `ludus-tour <gioco> --battaglia <dominio> [quante]`: combatte quel dominio in automatico, entro l'energia di un giorno. Spende energia
//! vera; il registro è `battles.json`. La squadra è quella che il gioco propone.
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
                    let now = match (gear.locked, gear.discarded) {
                        (Some(true), _) => "bloccato",
                        (_, Some(true)) => "scarto",
                        (Some(false), Some(false)) => "-",
                        _ => "non letto",
                    };
                    println!("{label:?}\t{now}\t{}\t{}\t{}\t{}\t×{pile}\t{}", gear.slot, gear.set, gear.main, gear.name, roles.join(", "));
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
            eprintln!("uso: ludus-tour <gioco> --etichetta <nome> (<set> <slot> | tutti) [--applica] [--al-massimo N]");
            return ExitCode::from(2);
        };
        let asks = match ask.map_or_else(|| files.to_tag(), |a| Ok(vec![a])) {
            Ok(asks) => asks,
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::FAILURE;
            }
        };
        let end = files.tag_live(role, &asks, apply, most, &mut |t| {
            let (g, pile) = (&t.gear, t.gear.pile.map_or("?".into(), |n| n.to_string()));
            println!("{:?}\t{}★ +{}\t{}\t{}\t{}\t{}\t×{pile}\t{:?}", t.label, g.rarity, g.level, g.slot, g.set, g.main, g.name, t.outcome);
        });
        return end.map_or_else(
            |error| {
                eprintln!("{error}");
                ExitCode::FAILURE
            },
            |()| ExitCode::SUCCESS,
        );
    }
    if let ["--riordina", page, rest @ ..] = words.as_slice() {
        let (undoubt, rest) = rest.strip_prefix(&["--togli-dubbi"]).map_or((false, rest), |rest| (true, rest));
        let (only, rest) = rest.strip_prefix(&["--solo-tenuti"]).map_or((false, rest), |rest| (true, rest));
        let Some(limits) = options(rest).filter(|_| !page.starts_with('-')) else {
            eprintln!("uso: ludus-tour <gioco> --riordina <pagina> [--togli-dubbi | --solo-tenuti] [--applica] [--al-massimo N]");
            return ExitCode::from(2);
        };
        let end = files.relabel_live(page, limits, (undoubt, only), &mut |v| match &v.tagged {
            Some(t) => println!("{}\t{:?}\t{}★ +{}\t{}\t{}\t{}\t{}\t{:?}", v.n + 1, t.label, t.gear.rarity, t.gear.level, t.gear.slot, t.gear.set, t.gear.main, t.gear.name, t.outcome),
            None => println!("{}\tnon riconosciuto", v.n + 1),
        });
        return match end {
            Ok(why) => {
                why.iter().for_each(|(why, n)| eprintln!("senza etichetta: {n}\t{why}"));
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        };
    }
    if let ["--inventario", pages @ ..] = words.as_slice() {
        let again = pages.contains(&"--rifai");
        let pages: Vec<String> = pages.iter().filter(|p| **p != "--rifai").map(|p| (*p).to_owned()).collect();
        let end = files.shoot_live(&pages, again, &mut |page, n, s| println!("{page}\t{n} pezzi\t{s:.1} s\t{:.0} ms l'uno", s * 1000.0 / n.max(1) as f64));
        return end.map_or_else(
            |error| {
                eprintln!("{error}");
                ExitCode::FAILURE
            },
            |()| ExitCode::SUCCESS,
        );
    }
    if let ["--leggi-foto", rest @ ..] = words.as_slice() {
        let start = std::time::Instant::now();
        return match files.sheets(rest.iter().find_map(|n| n.parse().ok()).unwrap_or(3), rest.contains(&"--rifai")) {
            Ok(all) => {
                all.iter().filter(|s| !s.doubts.is_empty()).for_each(|s| println!("{}#{}\t{}", s.page, s.n, s.doubts.join("; ")));
                let (read, sure) = (all.iter().filter(|s| s.item.is_some()).count(), all.iter().filter(|s| s.doubts.is_empty()).count());
                eprintln!("{} foto in {:.1} s: {read} lette, {sure} senza dubbi", all.len(), start.elapsed().as_secs_f64());
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        };
    }
    let done = match words.as_slice() {
        ["--unisci-inventario"] => Some(files.join_shelf().map(|(gear, weapons, unknown)| format!("{gear} pezzi, {weapons} armi; indossati da non si sa chi: {}", unknown.join(" ")))),
        ["--personaggi", rest @ ..] => Some(rest.first().map(|n| n.parse().map_err(|_| format!("«{n}» non è un numero"))).transpose().and_then(|most| files.album_live(most)).map(|(n, s)| format!("{n} personaggi in {s:.1} s, {:.0} ms l'uno", s * 1000.0 / n as f64))),
        ["--leggi-personaggi", rest @ ..] => Some(files.album_read(rest.first().and_then(|n| n.parse().ok()).unwrap_or(3)).map(|r| {
            r.roles.iter().flat_map(|role| role.doubts.iter().map(|d| format!("{}\t{d}", role.role.name))).for_each(|d| println!("{d}"));
            format!("{} personaggi in {:.1} s, {} dubbi, sconosciuti {:?}, errore {:?}", r.roles.len(), r.seconds, r.doubts(), r.skipped, r.error)
        })),
        ["--piani-del-gioco"] => Some(files.survey_live().map(|s| {
            s.sets.iter().for_each(|l| println!("{}\tposseduti {:?}\tper slot {:?}", l.set, l.owned, l.by_slot));
            format!("{} set; scarto automatico sotto la rarità massima: {:?}", s.sets.len(), s.junk)
        })),
        ["--compila-piano", set] => Some(files.fill_live(set).map(|cells| {
            cells.iter().for_each(|c| println!("{}\t{}\t{:?} → {:?}", c.slot, c.main, c.was, c.now));
            format!("«{set}»: {} principali; l'editor è aperto e non salvato", cells.len())
        })),
        ["--salva-piani", only @ ..] => {
            let start = std::time::Instant::now();
            let end = files.fill_all_live(only, &mut |set, cells| {
                let marks: Vec<String> = cells.iter().map(|c| format!("{} {} {}", c.slot, c.main, ["-", "blocco", "scarto"][usize::from(c.now[1]) + 2 * usize::from(c.now[0])])).collect();
                println!("{set}\t{}", marks.join("; "));
            });
            Some(end.map(|left| format!("fatto in {:.0} s; set che il gioco non elenca: {left:?}", start.elapsed().as_secs_f64())))
        }
        ["--piani"] => Some(files.plans().map(|(plans, rest)| {
            for p in &plans {
                let keep: Vec<String> = p.keep.iter().map(|(slot, mains)| format!("{slot}: {}", mains.iter().map(String::as_str).collect::<Vec<_>>().join(" "))).collect();
                let out: Vec<String> = p.out.iter().map(|(slot, why)| format!("{slot} fuori: {why}")).chain(p.leave.iter().map(|(slot, mains)| format!("{slot} senza segni: {}", mains.iter().map(String::as_str).collect::<Vec<_>>().join(" ")))).collect();
                let c = &p.count;
                println!("{}\t{}\t{}\tgiusti {}, troppo buoni {}, sbagliati {}, a Ludus {}, potenziati a rischio {}", p.set, keep.join("; "), out.join("; "), c.agreed, c.too_kind, c.wrong, c.left, p.grown.len());
            }
            format!("{} piani; {rest} caselle in set senza piano, a Ludus", plans.len())
        })),
        ["--proposte"] => Some(files.proposals().map(|all| {
            all.iter().for_each(|line| println!("{line}"));
            format!("{} personaggi", all.len())
        })),
        ["--divari"] => Some(files.gaps().map(|all| {
            all.iter().for_each(|line| println!("{line}"));
            format!("{} statistiche su cui le due fonti si contraddicono", all.len())
        })),
        ["--farm"] => Some(files.farm().map(|all| {
            all.iter().for_each(|line| println!("{line}"));
            format!("{} domini", all.len())
        })),
        ["--squadre"] => Some(files.squads().map(|all| {
            all.iter().for_each(|line| println!("{line}"));
            format!("{} squadre", all.len())
        })),
        _ => None,
    };
    if let Some(done) = done {
        let (Ok(said) | Err(said)) = &done;
        eprintln!("{said}");
        return if done.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE };
    }
    if let ["--battaglia", domain, rest @ ..] = words.as_slice() {
        let most = match rest {
            [] => Ok(1),
            [n] => n.parse::<usize>(),
            _ => "".parse(),
        };
        let Ok(most) = most else {
            eprintln!("uso: ludus-tour <gioco> --battaglia <dominio> [quante]");
            return ExitCode::from(2);
        };
        let end = files.battle_live(domain, most, &mut |f| println!("{}\t{} → {}\t{}", f.domain, f.energy, f.left.map_or("in corso".into(), |l| l.to_string()), f.seconds.map_or(String::new(), |s| format!("{s} s"))));
        let (Ok(said) | Err(said)) = &end;
        eprintln!("{said}");
        return if end.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE };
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

/// Se applicare, e quanti pezzi al più. Un'opzione sconosciuta o a metà è un errore: qui un refuso non deve diventare «senza tetto».
fn options(words: &[&str]) -> Option<(bool, u32)> {
    let (mut apply, mut most, mut words) = (false, u32::MAX, words.iter());
    while let Some(word) = words.next() {
        match *word {
            "--applica" => apply = true,
            "--al-massimo" => most = words.next()?.parse().ok()?,
            _ => return None,
        }
    }
    Some((apply, most))
}

fn tagging<'a>(words: &[&'a str]) -> Option<(&'a str, Option<ludus_tour::Ask>, bool, u32)> {
    let (role, ask, options) = match words {
        [role, "tutti", options @ ..] => (role, None, options),
        [role, set, slot, options @ ..] => (role, Some([set, slot]), options),
        _ => return None,
    };
    let (apply, most) = self::options(options)?;
    let names = ask.into_iter().flatten().chain([role]).all(|w| !w.starts_with('-'));
    let ask = ask.map(|[set, slot]| ludus_tour::Ask { slot: (*slot).to_owned(), set: (*set).to_owned(), mains: vec![], subs: vec![] });
    names.then_some((*role, ask, apply, most))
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
        assert_eq!(tagging(&["Ann", "tutti", "--applica", "--al-massimo", "3"]), Some(("Ann", None, true, 3)));
        assert!(tagging(&["Ann", "tutti", "cost3"]).is_none());
    }
}
