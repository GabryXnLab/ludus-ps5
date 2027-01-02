//! Il ritratto accanto alla barra del capo: dice chi è il nemico (docs/MISURE.md §DB.17). Qui si riconosce la barra dalla sua
//! cornice nera e si riduce il ritratto a pochi grigi; chi sia lo decide chi impara (`harness/src/ludus/dodge_enemy.py`).

use serde::Deserialize;

/// Posizioni a 640×360; ogni intervallo esclude la fine. Le soglie sono del gioco: `games/<gioco>/boss_face.json`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FaceSpec {
    /// Colonne della barra in cui si guarda la cornice.
    pub columns: [usize; 2],
    /// Righe della cornice, tutte nere.
    pub dark_rows: Vec<usize>,
    /// Righe della vita, mai nere: un'immagine tutta nera non è una barra.
    pub light_rows: Vec<usize>,
    /// Un punto è nero se il suo canale più alto sta sotto.
    pub dark_under: u8,
    pub min_dark: f64,
    pub max_dark: f64,
    pub rows: [usize; 2],
    pub cols: [usize; 2],
    /// Righe e colonne del ritratto ridotto.
    pub grid: [usize; 2],
    /// Con la barra a schermo, un ritratto ogni tanto basta.
    pub every_ms: u64,
}

impl FaceSpec {
    /// Da controllare al carico: dopo, ogni immagine alta `h` e larga `w` si legge senza uscire dai bordi.
    pub fn check(&self, w: usize, h: usize) -> Result<(), String> {
        let inside = |r: [usize; 2], max| r[0] < r[1] && r[1] <= max;
        let fits = inside(self.columns, w) && inside(self.cols, w) && inside(self.rows, h);
        let rows = !self.dark_rows.is_empty() && !self.light_rows.is_empty() && self.dark_rows.iter().chain(&self.light_rows).all(|&y| y < h);
        let grid = self.grid.iter().all(|&n| n > 0) && self.grid[0] <= self.rows[1].saturating_sub(self.rows[0]) && self.grid[1] <= self.cols[1].saturating_sub(self.cols[0]);
        (fits && rows && grid).then_some(()).ok_or_else(|| format!("righe, colonne o griglia fuori da {w}×{h}"))
    }
}

/// Il ritratto ridotto, in grigi, riga per riga; `None` senza la barra del capo. `rgb` è largo `w`.
pub fn face(spec: &FaceSpec, rgb: &[u8], w: usize) -> Option<Vec<u8>> {
    let px = rgb.as_chunks::<3>().0;
    let dark = |&y: &usize| {
        let row = &px[y * w + spec.columns[0]..y * w + spec.columns[1]];
        row.iter().filter(|p| p.iter().all(|&c| c < spec.dark_under)).count() as f64 / row.len() as f64
    };
    if !spec.dark_rows.iter().all(|y| dark(y) >= spec.min_dark) || !spec.light_rows.iter().all(|y| dark(y) <= spec.max_dark) {
        return None;
    }
    let [rows, cols] = spec.grid;
    let (h, l) = ((spec.rows[1] - spec.rows[0]) / rows, (spec.cols[1] - spec.cols[0]) / cols);
    let cell = |i: usize| {
        let (y0, x0) = (spec.rows[0] + i / cols * h, spec.cols[0] + i % cols * l);
        let sum: u32 = (y0..y0 + h).flat_map(|y| &px[y * w + x0..][..l]).flatten().map(|&c| u32::from(c)).sum();
        (sum / (3 * h * l) as u32) as u8
    };
    Some((0..rows * cols).map(cell).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> FaceSpec {
        serde_json::from_str(r#"{"columns":[0,10],"dark_rows":[0,2],"light_rows":[1],"dark_under":40,"min_dark":0.9,"max_dark":0.5,"rows":[0,4],"cols":[10,14],"grid":[2,2],"every_ms":5000}"#).unwrap()
    }

    /// 14×4: barra a sinistra, ritratto a destra con quattro quadri di grigio diverso.
    fn screen(life: u8) -> Vec<u8> {
        let px = |y: usize, x: usize| match (x < 10, y) {
            (true, 1) => life,
            (true, _) => 5,
            (false, _) => [10, 20, 30, 40][y / 2 * 2 + (x - 10) / 2],
        };
        (0..4).flat_map(|y| (0..14).flat_map(move |x| [px(y, x); 3])).collect()
    }

    #[test]
    fn the_bar_gives_the_portrait_and_a_black_screen_does_not() {
        assert_eq!(face(&spec(), &screen(200), 14), Some(vec![10, 20, 30, 40]));
        assert_eq!(face(&spec(), &screen(5), 14), None);
        assert_eq!(face(&spec(), &[200; 14 * 4 * 3], 14), None);
    }

    #[test]
    fn a_portrait_outside_the_image_is_refused() {
        assert!(spec().check(14, 4).is_ok());
        assert!(spec().check(13, 4).is_err());
        assert!(FaceSpec { grid: [5, 2], ..spec() }.check(14, 4).is_err());
        assert!(FaceSpec { rows: [4, 0], ..spec() }.check(14, 4).is_err());
    }
}
