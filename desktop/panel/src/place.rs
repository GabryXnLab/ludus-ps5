//! Dove e in quale forma stava la finestra l'ultima volta: `ludus/window.json`, accanto alla cartella dei giochi.

use serde::{Deserialize, Serialize};

use crate::data::{Loaded, Paths, read, write};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    Icon,
    #[default]
    Compact,
    Expanded,
}

/// `x` e `y`: distanza dell'icona dal lato destro e dall'alto. Assenti finché nessuno l'ha spostata.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub form: Form,
    pub icon: Option<(f32, f32)>,
}

impl Paths {
    fn place_path(&self) -> std::path::PathBuf {
        self.data.with_file_name("window.json")
    }

    pub fn load_place(&self) -> Loaded<Place> {
        read(&self.place_path())
    }

    pub fn save_place(&self, place: &Place) -> Result<(), String> {
        write(&self.place_path(), place)
    }
}
