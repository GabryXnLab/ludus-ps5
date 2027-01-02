//! La compilazione di un piano su un editor finto, disposto come quello vero (31/12).

use std::collections::BTreeMap;
use std::time::Duration;

use image::{Rgb, RgbImage};
use ludus_gear::read::Line;
use ludus_gear::GameProfile;
use ludus_tour::{Console, PlanScreens, SetPlan, Zone};

const SETS: [&str; 3] = ["Vow for Tomorrow", "Molten Rift", "Void Thunder"];

struct Game {
    screens: PlanScreens,
    profile: GameProfile,
    set: usize,
    /// Riga e colonna, quando l'editor è aperto.
    at: Option<(usize, usize)>,
    marks: BTreeMap<(usize, usize), [bool; 2]>,
    pressed: usize,
    lost: Vec<usize>,
    /// Pressioni sentite due volte.
    twice: Vec<usize>,
    /// L'interruttore dell'editor, e i set col piano attivo.
    armed: bool,
    /// Letture per cui l'avviso dell'ultimo segno resta a schermo.
    notice: usize,
    /// Quante volte `ludusd` rifiuta ancora il ✕ dopo che l'avviso è sparito.
    stale: usize,
    active: Vec<usize>,
    saved: BTreeMap<usize, BTreeMap<(usize, usize), [bool; 2]>>,
}

impl Game {
    fn new() -> Self {
        let read = |name: &str| std::fs::read_to_string(format!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../games/wuwa/{}"), name)).unwrap();
        let screens = PlanScreens::parse(&read("plans.json")).unwrap();
        Self { screens, profile: GameProfile::parse(&read("profile.json")).unwrap(), set: 0, at: None, marks: BTreeMap::new(), pressed: 0, lost: vec![], twice: vec![], armed: false, notice: 0, stale: 0, active: vec![], saved: BTreeMap::new() }
    }

    fn rows(&self) -> &[(String, Vec<String>)] {
        &self.screens.editor.as_ref().unwrap().rows
    }

    /// La tabella scorre solo quando la riga non ci sta: ne mostra otto.
    fn y(&self, row: usize) -> u32 {
        let top = self.at.map_or(0, |at| at.0.saturating_sub(7));
        150 + 50 * (row - top) as u32
    }

    fn hear(&mut self, button: &str) {
        let Some((row, column)) = self.at else {
            match button {
                "DN" => self.set = (self.set + 1).min(SETS.len() - 1),
                "T" => (self.at, self.armed, self.marks) = (Some((0, 0)), false, self.saved.get(&self.set).cloned().unwrap_or(std::mem::take(&mut self.marks))),
                "RT" | "O" => {}
                other => panic!("{other} nell'elenco: il gioco vero farebbe un danno"),
            }
            return;
        };
        let wide = |row: usize| self.rows()[row].1.len();
        match button {
            "RT" => self.at = Some((row, (column + 1).min(wide(row) - 1))),
            "LT" => self.at = Some((row, column.saturating_sub(1))),
            "DN" if row + 1 < self.rows().len() => self.at = Some((row + 1, column.min(wide(row + 1) - 1))),
            "DN" => {}
            "L2" | "L3" => {
                let n = usize::from(button == "L3");
                let mark = self.marks.entry((row, column)).or_default();
                let on = !mark[n];
                *mark = [false; 2];
                mark[n] = on;
                (self.notice, self.stale) = (11, 3);
            }
            "R3" => self.armed = !self.armed,
            "X" => {
                assert_eq!(self.notice, 0, "ludusd rifiuta il ✕ sopra «discarded»");
                self.saved.insert(self.set, std::mem::take(&mut self.marks));
                self.active.extend(self.armed.then_some(self.set));
                self.at = None;
            }
            other => panic!("{other} nell'editor: il gioco vero farebbe un danno"),
        }
    }
}

impl Console for Game {
    fn press(&mut self, button: &str, _: &str) -> Result<(), String> {
        if button == "X" && self.at.is_some() && self.stale > 0 {
            self.stale -= 1;
            return Err("schermata distruttiva di gioco («This Echo type will be automatically discarded»): ✕ bloccato".into());
        }
        self.pressed += 1;
        let times = if self.lost.contains(&self.pressed) { 0 } else { 1 + usize::from(self.twice.contains(&self.pressed)) };
        (0..times).for_each(|_| self.hear(button));
        Ok(())
    }

    fn look(&mut self, zones: &[Zone]) -> Result<Vec<Vec<Line>>, String> {
        // Non compare subito: le prime due letture dopo il tasto sono vuote.
        let warned = (1..=9).contains(&self.notice);
        self.notice = self.notice.saturating_sub(1);
        let s = &self.screens;
        let editor = s.editor.as_ref().unwrap();
        let line = |t: String| vec![Line { text: t, rect: [0.0, 0.0, 90.0, 18.0] }];
        Ok(zones.iter().map(|z| match self.at {
            None if *z == s.set.zone => line(format!("{} Management Plan{}", SETS[self.set], if self.active.contains(&self.set) { " Enabled" } else { "" })),
            Some(_) if *z == editor.notice.zone => if warned { line("This Echo type will".into()) } else { vec![] },
            Some(_) if *z == editor.set => line(format!("{} Management Plan", SETS[self.set])),
            None if *z == s.title.zone => line("Echo Management".into()),
            Some(_) if *z == editor.title.zone => line(editor.title.text.clone()),
            Some((row, column)) if (z[1]..z[1] + z[3]).contains(&self.y(row)) && z[0] > editor.arrows[column][0] => {
                let main = &self.rows()[row].1[column];
                line(self.profile.stats.iter().find(|s| s.id == *main).unwrap().names[0].clone())
            }
            _ => vec![],
        }).collect())
    }

    fn pixels(&mut self, [x, y, w, h]: Zone) -> Result<RgbImage, String> {
        let mut image = RgbImage::from_pixel(1280, 720, Rgb([20; 3]));
        if let Some((row, column)) = self.at {
            let left = self.screens.editor.as_ref().unwrap().arrows[column][0];
            let middle = self.y(row);
            (0..81).for_each(|n| image.put_pixel(left + 8 + n % 9, middle - 4 + n / 9, Rgb([240, 220, 110])));
            let state = self.marks.get(&(row, column)).copied().unwrap_or_default();
            for (dx, on, color) in [(246, state[0], [205, 60, 85]), (287, state[1], [246, 233, 174])] {
                (0..80).for_each(|n| image.put_pixel(left + dx + 1 + n % 20, middle - 9 + n / 20, Rgb(if on { color } else { [230; 3] })));
            }
        }
        if self.at.is_some() && self.armed {
            (965..995).for_each(|x| (36..50).for_each(|y| image.put_pixel(x, y, Rgb([250, 220, 90]))));
        }
        Ok(image::imageops::crop_imm(&image, x, y, w, h).to_image())
    }

    fn wait(&mut self, _: Duration) {}
}

fn plan() -> SetPlan {
    let keep = |mains: &[&str]| mains.iter().map(|m| (*m).to_owned()).collect();
    SetPlan {
        set: "Molten Rift".into(),
        keep: [("cost4".to_owned(), keep(&["crit_rate", "crit_dmg"])), ("cost1".to_owned(), keep(&["atk_pct"]))].into(),
        out: [("cost3".to_owned(), "una guida tace".to_owned())].into(),
        absent: Default::default(),
        leave: BTreeMap::new(),
        count: Default::default(),
        grown: vec![],
    }
}

/// Dall'elenco in poi: menu e colonna li prova già `databank`.
fn fill(game: &mut Game) -> Result<(), String> {
    game.screens.enter.clear();
    let (screens, profile) = (game.screens.clone(), game.profile.clone());
    screens.fill(game, &profile, &plan()).map(|_| ())
}

fn done(game: &Game) -> Vec<(String, String, [bool; 2])> {
    let all = game.rows().iter().enumerate().flat_map(|(r, (slot, mains))| mains.iter().enumerate().map(move |(c, m)| (r, c, slot.clone(), m.clone())));
    all.map(|(r, c, slot, main)| (slot, main, game.marks.get(&(r, c)).copied().unwrap_or_default())).filter(|(_, _, m)| *m != [false; 2]).collect()
}

fn expected() -> Vec<(String, String, [bool; 2])> {
    let (lock, discard) = ([false, true], [true, false]);
    let all = [("cost4", "crit_rate", lock), ("cost4", "crit_dmg", lock), ("cost4", "atk_pct", discard), ("cost4", "hp_pct", discard), ("cost4", "def_pct", discard), ("cost4", "heal", discard),
        ("cost1", "atk_pct", lock), ("cost1", "hp_pct", discard), ("cost1", "def_pct", discard)];
    all.map(|(s, m, k)| (s.to_owned(), m.to_owned(), k)).to_vec()
}

#[test]
fn every_main_gets_its_mark_and_a_slot_out_of_the_plan_none() {
    // Anche con tasti persi: nell'elenco, nell'editor, su un segno.
    for lost in [vec![], vec![2], vec![5, 9], vec![4, 6, 12, 20]] {
        let mut game = Game::new();
        game.lost = lost.clone();
        assert_eq!((fill(&mut game), game.at.is_some()), (Ok(()), true), "{lost:?}");
        assert_eq!(done(&game), expected(), "{lost:?}");
    }
}

/// Un piano già compilato a metà o male si corregge, compresi i segni da togliere.
#[test]
fn marks_already_there_are_put_right() {
    let mut game = Game::new();
    game.marks = [((0, 0), [true, false]), ((0, 1), [false, true]), ((3, 0), [true, false]), ((8, 0), [false, true])].into();
    fill(&mut game).unwrap();
    assert_eq!(done(&game), expected());
}

/// Un tasto sentito due volte salta una casella: ci si ferma prima di segnare quella sbagliata.
#[test]
fn a_skipped_main_stops_it() {
    let mut game = Game::new();
    // 1 verso l'elenco, 2 il set, 3 l'editor, 4 il primo segno, 5 a destra, 6 il segno, 7 giù.
    game.twice = vec![7];
    assert!(fill(&mut game).unwrap_err().contains("non premo altro"));
    assert_eq!(done(&game).len(), 2);
}

#[test]
fn a_set_that_is_not_listed_opens_nothing() {
    let mut game = Game::new();
    game.screens.enter.clear();
    let (screens, profile) = (game.screens.clone(), game.profile.clone());
    let end = screens.fill(&mut game, &profile, &SetPlan { set: "Nessuno".into(), ..plan() });
    assert!(end.unwrap_err().contains("non è nell'elenco"));
    assert_eq!(game.at, None);
}

/// Un giro solo: i piani nuovi si salvano attivi, uno già attivo non si riapre, un set senza piano non si tocca.
#[test]
fn one_pass_saves_every_missing_plan() {
    let energy = SetPlan { set: "Void Thunder".into(), out: BTreeMap::new(), leave: [("cost3".to_owned(), ["energy".to_owned()].into())].into(), keep: [("cost3".to_owned(), ["electro".to_owned()].into())].into(), ..plan() };
    let elsewhere = SetPlan { set: "Altrove".into(), ..plan() };
    // Persi uno alla volta: nessuno, △, R3 e ✕ del primo set.
    for lost in [0, 3, 31, 32] {
        let mut game = Game::new();
        (game.screens.enter, game.screens.leave, game.lost) = (vec![], vec![], vec![lost]);
        let (screens, profile) = (game.screens.clone(), game.profile.clone());
        let mut names = Vec::new();
        let left = screens.fill_all(&mut game, &profile, &[energy.clone(), plan(), elsewhere.clone()], &mut |set, _| names.push(set.to_owned()));
        assert_eq!((left, &names[..], &game.active[..]), (Ok(vec!["Altrove".to_owned()]), &["Molten Rift".to_owned(), "Void Thunder".to_owned()][..], &[1, 2][..]), "{lost}");
        game.marks = game.saved[&1].clone();
        assert_eq!(done(&game), expected());
        game.marks = game.saved[&2].clone();
        let cost3: Vec<_> = done(&game).into_iter().filter(|m| m.0 == "cost3").collect();
        assert_eq!((cost3.len(), cost3.iter().any(|m| m.1 == "energy"), cost3.iter().filter(|m| m.2[1]).count()), (9, false, 1));
        // Rilanciato, non apre più nulla.
        (game.set, game.lost) = (0, vec![]);
        let before = game.saved.clone();
        screens.fill_all(&mut game, &profile, &[plan(), energy.clone()], &mut |set, _| panic!("{set} riaperto")).unwrap();
        assert_eq!(game.saved, before);
    }
}

/// Un set che esiste in un costo solo (Shadow of Shattered Dreams, 1/1): l'editor ne mostra solo le righe, e oltre non si va.
#[test]
fn a_set_with_one_cost_ends_at_its_last_row() {
    for only in ["cost4", "cost1"] {
        let mut game = Game::new();
        game.screens.enter.clear();
        let (screens, profile) = (game.screens.clone(), game.profile.clone());
        // A schermo ci sono solo le righe che il set ha.
        game.screens.editor.as_mut().unwrap().rows.retain(|(slot, _)| slot == only);
        let absent = ["cost1", "cost3", "cost4"].into_iter().filter(|s| *s != only).map(str::to_owned).collect();
        let cells = screens.fill(&mut game, &profile, &SetPlan { absent, ..plan() }).unwrap();
        assert!(cells.iter().all(|c| c.slot == only));
        assert_eq!(done(&game), expected().into_iter().filter(|m| m.0 == only).collect::<Vec<_>>());
    }
}
