//! Parti del gateway che valgono su ogni piattaforma.

use ludus_gateway::tokens::Tokens;

/// Il salvataggio passa da un file temporaneo e `rename`: deve sostituire anche un elenco già presente.
#[test]
fn tokens_si_risalvano_sopra_il_file_esistente() {
    let path = std::env::temp_dir().join(format!("ludus-gw-tokens-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let mut tokens = Tokens::default();
    tokens.insert("primo", "aaa");
    tokens.save(&path).unwrap();
    tokens.insert("secondo", "bbb");
    tokens.save(&path).unwrap();
    let read = Tokens::load(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!((read.check("aaa"), read.check("bbb")), (Some("primo"), Some("secondo")));
}

/// Su Windows non c'è un `ludusd`: la richiesta dice perché invece di fallire in modo opaco.
#[cfg(not(unix))]
#[test]
fn ask_dice_che_il_demone_e_solo_linux() {
    let err = ludus_gateway::video::ask(std::path::Path::new("assente"), ludus_proto::Command::Status).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::Unsupported);
}
