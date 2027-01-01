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

/// La forma della colonna. Con la vista grande aperta si riduce a icona, perché le starebbe sopra; chiusa quella torna
/// com'era, salvo che nel frattempo l'utente ne abbia scelta un'altra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stance {
    form: Form,
    before: Option<Form>,
}

impl Stance {
    pub fn new(form: Form) -> Self {
        Self { form, before: None }
    }

    pub fn form(&self) -> Form {
        self.form
    }

    /// Quella da ritrovare al prossimo avvio: l'icona della vista grande non è una scelta dell'utente.
    pub fn chosen(&self) -> Form {
        self.before.unwrap_or(self.form)
    }

    pub fn choose(&mut self, form: Form) {
        *self = Self::new(form);
    }

    pub fn studio_opened(&mut self) {
        *self = Self { form: Form::Icon, before: Some(self.chosen()) };
    }

    pub fn studio_closed(&mut self) {
        *self = Self::new(self.chosen());
    }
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
