# Test su Windows

Job manuale [`.github/workflows/windows.yml`](../../.github/workflows/windows.yml): `gh workflow run windows.yml --ref <ramo>`.
In un repo privato i minuti Windows valgono il doppio: un giro per prova.

| Data | Giro | Ambiente | Esito |
|---|---|---|---|
| 2026-12-23 | `51378561399`, commit `b0bb0f7` | `windows-latest`, toolchain 1.99.0, `cargo test --workspace` | 166 superati, 0 falliti, 6 ignorati; `ludus version` → `ludus 0.1.0`; durata 13 min |

Ignorati (`#[ignore]`, lo sono anche su Linux): uno richiede ffmpeg con VAAPI, tre `uv` e rapidocr, due sono casi aperti.

Non girano su Windows (`cfg(unix)`, perché avviano `ludusd`, socket Unix, `sh` o `/proc`): tutti i test di
`ludus-life`; in `ludusd` i moduli `demo`, `life`, `nav`, `owner`, `rec`, `reflex`, `screens`, `socket`; in
`ludus-gateway` il modulo `gateway`.

Controllo di non regressione su Linux x86 (2026-12-23, PC di casa, `cargo test --workspace`): 255 superati, 0 falliti,
6 ignorati.
