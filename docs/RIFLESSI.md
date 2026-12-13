# Riflessi: dalla registrazione all'assistenza

Un riflesso è una regola (condizione `audio` o `color`, azione a tasti) che `ludusd` valuta nel ciclo veloce,
senza rete. Cinque passi, in quest'ordine; ognuno si ripete finché i numeri tornano. Formato delle regole:
`docs/ARCHITETTURA.md` §6.

## Dove stanno le cose

`<workspace>` è `$LUDUS_WORKSPACE` (predefinito `~/ludus-workspace`).

- regole: `<workspace>/games/<id>/triggers/<nome>.json`
- campioni audio: `<workspace>/games/<id>/sounds/<nome>.wav` + `<nome>.json` (soglia e bande)
- `--rules` prende i percorsi relativi al workspace, con o senza `.json`: `games/zzz/triggers/dodge`

## I cinque passi

1. **Registra 2 s e taglia il campione.** Con il demone attivo: `ludus rec <cartella>` ... `ludus rec-stop`
   (la sessione ha audio e frame). Poi, dato l'istante `t_ms` del suono (ms della sessione):
   `ludus sound cut <sessione> <t_ms> <workspace>/games/<id>/sounds/<nome> [--ms 2000]`.
   Per una regola `color` non serve il campione: servono colore e roi (nel frame logico 1280×720).
2. **Taratura (solo audio).** `ludus sound tune <campione> <sessione>... --marks t1,t2,…` prova le soglie sulle
   sessioni, con gli inizi veri dei suoni come segni, e dà rilevati e falsi all'ora. Scrivi la soglia scelta nel
   `.json` del campione o nella regola (`threshold`).
3. **Test su clip.** `ludus reflex test <regola> <sessione> [--marks t1,t2,…]` rifà girare la regola sulla
   sessione come farà il demone (audio a blocchi da 10 ms, frame in ordine di tempo) e stampa gli istanti di
   scatto; con i segni dà rilevati, falsi e ritardo (p50, p95). Le condizioni `screen` ed `event` non si
   riproducono (servono cascata e demone): il comando lo avvisa. Si passa solo con falsi 0 sulle clip senza il
   suono.
4. **Ombra.** `ludus assist on --rules <regola> --shadow`: la regola scatta davvero ma non preme; ogni scatto è
   un evento `reflex.fired` con `shadow: true` (`ludus events`). Si gioca normalmente e si controlla che gli
   scatti cadano dove un umano avrebbe premuto. Elenco e stato: `ludus reflex list`; una regola che dà fastidio
   si spegne con `ludus reflex disable <id>` (resta caricata) e si riaccende con `ludus reflex enable <id>`.
5. **Assistenza.** `ludus assist on --rules <regola>` (solo regole `assist: true`; opzioni `--ttl <s>`,
   predefinito 7200 s). Preme solo tasti e grilletti, mai levette; il guardrail vale come per l'agente.
   `ludus assist off` spegne tutto.

Una regola sospesa (`max_fires`, `burst`, `ttl`) lo dice in `ludus reflex list` e con un evento; si corregge la
causa e si ricarica con un nuovo `assist on --rules`.
