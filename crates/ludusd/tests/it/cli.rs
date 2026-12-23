//! La CLI `ludus` come processo, sui comandi che valgono su ogni piattaforma.

use std::process::Command;

use crate::common::tmp;

/// Windows non definisce `HOME`: la cartella predefinita della libreria parte da `USERPROFILE`.
#[test]
fn screen_learn_usa_userprofile_senza_home() {
    let home = tmp("cli-userprofile");
    let png = home.join("frame.png");
    image::GrayImage::new(4, 2).save(&png).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_ludus"))
        .args(["screen", "learn", "ps5.home"])
        .arg(&png)
        .env_remove("HOME")
        .env_remove("LUDUS_SCREENS")
        .env_remove("LUDUS_WORKSPACE")
        .env("USERPROFILE", &home)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(home.join("ludus-workspace/ps5/screens/ps5_home_00.png").is_file());
}

/// Senza demone (solo Linux) un comando che lo richiede fallisce e dice perché.
#[cfg(not(unix))]
#[test]
fn status_dice_che_il_demone_e_solo_linux() {
    let out = Command::new(env!("CARGO_BIN_EXE_ludus")).arg("status").output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("solo Linux"));
}
