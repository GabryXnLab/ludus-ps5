mod cascade;
mod effect;
mod fixtures;
#[path = "../support/fixtures.rs"]
mod support;
mod synthetic;
mod title_reread;

/// Limite di sicurezza delle attese sull'OCR finto: oltre questo la prova fallisce invece di restare appesa.
const STUCK: std::time::Duration = std::time::Duration::from_secs(30);
