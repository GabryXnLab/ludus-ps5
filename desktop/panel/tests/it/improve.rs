use std::sync::Mutex;

use ludus_gear::improve::{Move, Order, Wear};
use ludus_gear::lift::Whole;
use ludus_gear::limits::NO_LIMIT;
use ludus_gear::raise::{Act, End, Journal, Pending};
use ludus_gear::upgrade::Limits;
use ludus_gear::{GameProfile, Gear, Inventory};
use ludus_panel::command::Live;
use ludus_panel::data::{GameData, Loaded};
use ludus_panel::improve::Close;
use ludus_panel::limits::{Cap, set_cap, set_day_cap, undeclare};
use ludus_panel::state::Activity;
use ludus_panel::{Command, Executor, Ludusd, Panel, Paths, Update, demo};
use ludus_tour::Start;

const WHO: &str = "r1";

/// Un personaggio letto per intero, con un pezzo libero mai potenziato e uno di un altro che gli starebbero bene.
fn data() -> GameData {
    let mut data = demo::data(GameProfile::parse(include_str!("../fixtures/profile.json")).unwrap());
    let Loaded::Ready(Inventory { roles, gear, .. }) = &mut data.inventory else { unreachable!() };
    let mut of = |id: &str| gear.iter().filter(|g| g.equipped_by.as_deref() == Some(id)).count();
    for role in roles.iter_mut() {
        role.filled = Some(of(&role.id));
    }
    data
}

fn opened(data: GameData) -> Panel {
    let mut panel = Panel::default();
    panel.open("prova", Ok(data));
    panel.open_improve(WHO);
    compute(&mut panel);
    panel
}

fn compute(panel: &mut Panel) {
    let job = panel.plan_job().expect("una proposta da calcolare");
    assert!(panel.plan_job().is_none(), "una alla volta");
    panel.planned(job.run());
}

fn order(panel: &Panel) -> Order {
    let Some(Command::Improve { start: Start::New(order), .. }) = panel.improve(false) else { panic!("{:?}", panel.blocked()) };
    order
}

fn journal(panel: &mut Panel, change: impl FnOnce(&mut Journal)) {
    let mut journal = Journal::new(order(panel), 40.0);
    change(&mut journal);
    panel.apply(Update::Journal { game: "prova".into(), journal: Some(Box::new(journal)) });
}

#[test]
fn the_offer_shows_every_cap_and_says_when_what_is_owned_was_not_read() {
    let panel = opened(data());
    let (Ok(offer), false) = panel.offer().unwrap() else { panic!() };
    assert!(!offer.tries.is_empty() && offer.fit <= offer.tries.len());
    let game = panel.game.as_ref().unwrap();
    assert_eq!(offer.purses.len(), game.limits.budget.len());
    for purse in &offer.purses {
        assert!(purse.cap.max().is_some_and(|cap| purse.most <= cap && cap <= purse.top));
        assert_eq!(purse.owned, None, "«polvere» non è fra le risorse lette: non è zero");
    }
    assert_eq!(order(&panel).limits, game.limits);
}

/// Una risorsa senza tetto si spende lo stesso: la pagina la dice, e senza nessun altro limite non si parte.
#[test]
fn a_resource_without_a_cap_is_still_shown_and_needs_another_limit() {
    let mut panel = opened(data());
    let limits = &mut panel.game.as_mut().unwrap().limits;
    limits.unlimited = std::mem::take(&mut limits.budget).into_keys().collect();
    assert!(panel.improve(false).is_none(), "nessun limite: non si parte");
    panel.game.as_mut().unwrap().limits.levelings = Some(100.0);
    let offer = panel.offer().unwrap().0.unwrap();
    assert!(offer.purses.len() == 1 && offer.purses[0].cap == Cap::Unlimited && offer.purses[0].most > 0, "{:?}", offer.purses);
    assert_eq!(order(&panel).limits.levelings, Some(100.0));
}

/// Una risorsa mai dichiarata ferma i pezzi che la costano, e la pagina la nomina invece di tacerla.
#[test]
fn an_undeclared_resource_is_shown_and_not_spent() {
    let mut panel = opened(data());
    panel.game.as_mut().unwrap().limits = Limits { levelings: Some(100.0), max_pieces: 10, min_chance: 0.05, ..Default::default() };
    panel.replan();
    compute(&mut panel);
    let offer = panel.offer().unwrap().0.unwrap();
    assert!(!offer.tries.is_empty());
    let purse = &offer.purses[0];
    assert_eq!((offer.fit, purse.cap, purse.most), (0, Cap::Undeclared, 0));
}

/// Il racconto di un ordine dice anche cosa si è speso senza un tetto.
#[test]
fn the_story_lists_what_has_no_cap() {
    let mut panel = opened(data());
    set_cap(&mut panel.game.as_mut().unwrap().limits, "polvere", None);
    panel.game.as_mut().unwrap().limits.levelings = Some(5.0);
    journal(&mut panel, |j| j.spent = [("polvere".into(), 30)].into());
    let used = panel.game.as_ref().unwrap().story().unwrap().used;
    assert_eq!(used.iter().map(|u| (u.id.as_str(), u.spent, u.cap)).collect::<Vec<_>>(), [("polvere", 30, Cap::Unlimited)]);
}

/// Tolti tutti i limiti dalla finestra non si parte, e si legge il perché; rimesso uno solo, si parte.
#[test]
fn without_any_limit_the_start_is_off_and_says_why() {
    let mut panel = opened(data());
    assert!(panel.edit_limits(|l| set_cap(l, "polvere", None), |_| Ok(())));
    compute(&mut panel);
    let blocked = panel.blocked();
    assert!(blocked.real.as_ref().unwrap().contains(NO_LIMIT) && blocked.dry == blocked.real, "{blocked:?}");
    assert!(panel.edit_limits(|l| set_day_cap(l, "polvere", Some(1_000)), |_| Ok(())));
    compute(&mut panel);
    assert!(panel.improve(false).is_some(), "{:?}", panel.blocked());
}

/// Coi limiti illeggibili si vedono quelli di partenza, che l'utente può aver cambiato: non ci si spende.
#[test]
fn unreadable_limits_stop_the_start() {
    let panel = opened(GameData { limits: Loaded::Failed("limits.json: rotto".into()), ..data() });
    assert!(panel.improve(false).is_none() && panel.blocked().real.unwrap().contains("limits.json"));
}

/// Su questo si decide il tetto: coi materiali interi un pezzo può costare più del suo costo teorico.
#[test]
fn the_worst_case_is_shown_next_to_the_theoretical_cost() {
    let whole = || Whole { experience: "polvere".into(), unit: 20, coin: "polvere".into(), per_coin: 10 };
    let polvere = |cost: &[(String, u64)]| cost.iter().map(|(_, v)| v).sum::<u64>();
    // Senza la misura non si inventa un numero.
    let offer = opened(data()).offer().unwrap().0.unwrap();
    assert!(offer.tries.iter().all(|t| t.worst.is_none()) && offer.purses.iter().all(|p| p.worst.is_none() && p.covers.is_none()));

    let mut panel = opened(GameData { whole: Some(whole()), ..data() });
    let offer = panel.offer().unwrap().0.unwrap();
    let new = offer.tries.iter().find(|t| t.level == 0).unwrap();
    // 10 → 20 e 30 → 40, più una moneta a passo per l'esperienza di troppo.
    assert_eq!((polvere(&new.cost), polvere(new.worst.as_ref().unwrap())), (40, 62));
    let sum = |of: &dyn Fn(&ludus_panel::improve::TryRow) -> u64| offer.tries[..offer.fit].iter().map(of).sum::<u64>();
    let purse = &offer.purses[0];
    assert_eq!((purse.need, purse.worst), (sum(&|t| polvere(&t.cost)), Some(sum(&|t| polvere(t.worst.as_ref().unwrap())))));
    assert_eq!(purse.most, purse.worst.unwrap().min(purse.cap.max().unwrap()));

    // Un tetto pari al costo teorico del primo pezzo lo lascia partire, ma non basta a finirlo nel caso peggiore.
    let first = polvere(&offer.tries[0].cost);
    panel.game.as_mut().unwrap().limits.budget.values_mut().for_each(|v| *v = first);
    panel.replan();
    compute(&mut panel);
    let offer = panel.offer().unwrap().0.unwrap();
    assert!(offer.fit > 0 && offer.purses[0].worst.unwrap() > first);
    assert_eq!((offer.purses[0].most, offer.purses[0].covers), (first, Some(0)));
}

#[test]
fn a_changed_limit_makes_the_old_offer_unusable_until_it_is_recomputed() {
    let mut panel = opened(data());
    assert!(panel.improve(false).is_some());
    panel.game.as_mut().unwrap().limits.budget.values_mut().for_each(|v| *v = 0);
    panel.replan();
    assert!(panel.offer().unwrap().1 && panel.improve(false).is_none(), "{:?}", panel.blocked());
    compute(&mut panel);
    let offer = panel.offer().unwrap().0.unwrap();
    assert_eq!(offer.fit, 0);
    assert!(offer.purses.iter().all(|p| p.most == 0));
}

#[test]
fn a_piece_seen_but_not_read_stops_the_offer() {
    let mut data = data();
    let Loaded::Ready(inventory) = &mut data.inventory else { unreachable!() };
    inventory.roles[1].filled = Some(3);
    inventory.gear.retain(|g| g.id != "g10");
    let panel = opened(data);
    assert!(panel.offer().unwrap().0.unwrap_err().contains("letti"));
    assert!(panel.improve(true).is_none() && panel.improve(false).is_none());
}

#[test]
fn what_the_game_cannot_do_yet_is_said_before_starting() {
    let mut data = data();
    data.missing.real = Some("le schermate non sono registrate".into());
    let panel = opened(data);
    assert!(panel.blocked().real.unwrap().contains("non sono registrate"));
    assert!(panel.improve(false).is_none() && panel.improve(true).is_some(), "la prova si può");
}

#[test]
fn a_half_done_order_must_be_resumed_or_closed_first() {
    let mut panel = opened(data());
    let piece = panel.game.as_ref().unwrap().data.inventory.ready().unwrap().gear[0].clone();
    journal(&mut panel, |j| {
        j.end = Some(End::Doubt("il video è caduto".into()));
        j.pending = Some(Pending { at: None, act: Act::Level(5), cost: [].into(), owned: [].into(), before: piece });
    });
    assert!(panel.improve(false).is_none() && panel.improve(true).is_none());
    assert!(matches!(panel.resume_order(), Some(Command::Improve { start: Start::Resume, .. })));
    let (close, text) = panel.game.as_ref().unwrap().story().unwrap().end.unwrap();
    assert!(close == Close::Doubt && text.contains("il video è caduto"), "{text}");
    panel.apply(Update::Journal { game: "prova".into(), journal: None });
    assert!(panel.improve(false).is_some() && panel.resume_order().is_none());
}

/// Chi preme deve sapere cosa riparte, anche se lo scambio si è fermato prima del primo tasto.
#[test]
fn resuming_says_who_and_which_pieces_are_left() {
    let mut panel = opened(data());
    let game = panel.game.as_ref().unwrap();
    let gear = &game.data.inventory.ready().unwrap().gear;
    let worn = gear.iter().find(|g| g.equipped_by.as_deref() == Some(WHO)).unwrap().clone();
    let other = gear.iter().find(|g| g.equipped_by.as_deref().is_some_and(|r| r != WHO) && g.slot == worn.slot).unwrap().clone();
    let (who, from) = (game.role_name(WHO), game.role_name(other.equipped_by.as_deref().unwrap()));
    let to = Move { role: WHO.into(), gear: other.id.clone(), slot: other.slot.clone(), replaces: Some(worn.id.clone()), from: other.equipped_by.clone() };
    let main = |g: &Gear| game.data.profile.stats.iter().find(|s| s.id == g.main).unwrap().names[0].clone();
    let line = format!("{} ({}) (era di {from}) → {who}, al posto di {} ({})", other.name, main(&other), worn.name, main(&worn));
    for begun in [false, true] {
        journal(&mut panel, |j| {
            j.order.wear = Some(Wear { moves: vec![to.clone()], then: [].into() });
            j.end = Some(End::Stopped);
            if begun {
                (j.raised, j.moves) = (Some(End::Finished), vec![to.clone()]);
            }
        });
        let story = panel.game.as_ref().unwrap().story().unwrap();
        assert_eq!((story.left, story.resume), (vec![line.clone()], format!("Riprendi {who}: 1 pezzo da equipaggiare")));
        assert!(panel.resume_order().is_some());
        panel.apply(Update::Journal { game: "prova".into(), journal: None });
    }
}

#[test]
fn the_story_says_what_each_piece_cost_and_became() {
    let mut panel = opened(data());
    let done = demo::journal(&panel, true).unwrap();
    let (spent, steps) = (done.spent.clone(), done.steps.len());
    assert!(steps > 1);
    panel.apply(Update::Journal { game: "prova".into(), journal: Some(Box::new(done)) });
    let story = panel.game.as_ref().unwrap().story().unwrap();
    let total: u64 = story.bought.iter().flat_map(|b| &b.cost).map(|(_, v)| v).sum();
    assert_eq!(total, spent.values().sum::<u64>(), "la spesa per pezzo torna col totale");
    assert!(story.bought.iter().all(|b| b.to > b.from && !b.subs.is_empty()));
    assert_eq!(story.end.unwrap().0, Close::Done);
    assert!(panel.resume_order().is_none(), "un ordine finito non si riprende");
}

/// I pezzi cambiano a ogni passo: la proposta si rifà una volta sola, alla fine.
#[test]
fn while_an_order_runs_nothing_else_starts_and_the_offer_waits() {
    let mut panel = opened(data());
    panel.apply(Update::Activity(Activity::Improving { stopping: false }));
    panel.replan();
    assert!(panel.plan_job().is_none() && panel.improve(false).is_none() && panel.resume_order().is_none());
    panel.apply(Update::Halting);
    assert_eq!(panel.activity, Activity::Improving { stopping: true });
    panel.apply(Update::Activity(Activity::Idle));
    assert!(panel.plan_job().is_some());
}

/// Passa dai file veri fino a dove comincerebbe il gioco: senza le schermate registrate non parte e non perde l'ordine di prima.
#[test]
fn the_executor_refuses_a_game_without_screens_and_frees_the_controller() {
    let dir = tempfile::tempdir().unwrap();
    let panel = opened(data());
    let paths = Paths { games: dir.path().into(), data: dir.path().into() };
    let live = Live { ludusd: Ludusd { socket: dir.path().join("niente.sock") }, paths, reading: Default::default(), halt: Default::default() };
    let updates = Mutex::new(Vec::new());
    live.run(panel.improve(false).unwrap(), &|u| updates.lock().unwrap().push(u));
    let updates = updates.into_inner().unwrap();
    assert!(matches!(updates.last(), Some(Update::Refused(why)) if why.starts_with("Non partito")), "{updates:?}");
    assert!(updates.contains(&Update::Activity(Activity::Idle)));
    assert!(!live.reading.load(std::sync::atomic::Ordering::Relaxed));
}

/// La conferma nomina ogni risorsa coi suoi tre stati, e «non dichiarata» non diventa mai «nessun limite».
#[test]
fn the_confirmation_says_the_three_states() {
    let line = |panel: &Panel| panel.offer().unwrap().0.unwrap().purses[0].line();
    let mut panel = opened(data());
    assert!(line(&panel).unwrap().contains("(tetto "), "{:?}", line(&panel));
    assert!(panel.edit_limits(|l| { set_cap(l, "polvere", None); l.levelings = Some(100.0); }, |_| Ok(())));
    compute(&mut panel);
    assert!(line(&panel).unwrap().contains("(nessun limite, posseduto non letto)"), "{:?}", line(&panel));
    // Il tetto del giorno frena anche ciò che si annuncia.
    assert!(panel.edit_limits(|l| set_day_cap(l, "polvere", Some(50)), |_| Ok(())));
    compute(&mut panel);
    let purse = panel.offer().unwrap().0.unwrap().purses.remove(0);
    assert!(purse.most <= 50 && purse.line().unwrap().contains("al più 50 nelle ultime 24 ore"), "{purse:?}");
    assert!(panel.edit_limits(|l| undeclare(l, "polvere"), |_| Ok(())));
    compute(&mut panel);
    let said = line(&panel).unwrap();
    assert!(said.contains("non dichiarata") && !said.contains("nessun limite"), "{said}");
}

/// La corsa nomina anche ciò che non spende perché non è dichiarato.
#[test]
fn the_run_says_what_it_does_not_spend() {
    let mut panel = opened(data());
    journal(&mut panel, |j| {
        undeclare(&mut j.order.limits, "polvere");
        j.order.limits.unlimited = ["altro".to_owned()].into();
    });
    let used = panel.game.as_ref().unwrap().story().unwrap().used;
    let said: Vec<_> = used.iter().map(|u| (u.id.as_str(), u.cap, u.text())).collect();
    assert_eq!(said, [("altro", Cap::Unlimited, "0 · nessun limite".into()), ("polvere", Cap::Undeclared, "non dichiarata · non la spende".into())]);
    journal(&mut panel, |j| j.spent = [("polvere".into(), 30), ("ignota".into(), 7)].into());
    let used = panel.game.as_ref().unwrap().story().unwrap().used;
    assert!(used.iter().any(|u| u.text().starts_with("30 / ")) && used.iter().any(|u| u.text() == "7 · non dichiarata"), "{used:?}");
}
