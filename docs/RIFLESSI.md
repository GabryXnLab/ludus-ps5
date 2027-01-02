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
   Se l'istante non si conosce (un suono che annuncia un attacco), lo trova `sound find`: si combatte con
   `ludus demo <ambito> <nome>` attivo e a ogni reazione si lancia `ludus demo-mark barra` (o si preme R1), poi
   `ludus sound find <sessione>... --out <workspace>/games/<id>/sounds/<nome> [--mark-text barra] [--buttons R1]
   [--before 1200] [--len 150]`. Servono almeno 12 segni, meglio 30 o più; il ritardo della mano, qualche segno
   mancante e qualcuno di troppo non disturbano. `--buttons ""` ignora i tasti. Scrive il suono migliore con la
   sua soglia e le alternative come `<nome>_2`…, e stampa gli inizi da dare a `--marks` nei passi 2 e 3. `--len`
   è anche il ritardo dello scatto: più corto = prima, ma meno sicuro (sotto 120 ms i suoni veri si perdono). La
   colonna «da parte» conta i segni mai usati nella ricerca: è quella a dire se il suono è vero. «Nessun suono
   affidabile» = niente file scritti, servono più segni. Uno scatto lontano dai segni può essere un attacco a cui
   non si è reagito: si riascolta prima di chiamarlo falso. Un suono che segue sempre l'attacco può passare per
   l'annuncio: si riascolta anche il campione.
   Per una regola `color` non serve il campione: servono colore e roi (nel frame logico 1280×720).
   Per un lampo piccolo in un punto qualsiasi: roi intera e `min_share` basso (quota minima dei pixel col colore,
   predefinito 0.5; es. 0.0002 sono circa 400 px di un 1920×1080). Ogni elemento fisso di quel colore conta
   nella quota: si verifica con `reflex test` sulle clip senza il lampo.
   Per due rette rosse che si incrociano su un punto (mirini, croci d'attacco) c'è `red_cross`.
2. **Taratura (solo audio).** `ludus sound tune <campione> <sessione>... --marks t1,t2,…` prova le soglie sulle
   sessioni, con gli inizi veri dei suoni come segni, e dà rilevati e falsi all'ora. Scrivi la soglia scelta nel
   `.json` del campione o nella regola (`threshold`).
   **Suono sotto musica e colpi**: il metodo predefinito (`mel`) su un suono sommato a un fondo forte resta sotto soglia. Se il
   gioco ripete sempre lo stesso file, nel `.json` si mette `"method": "wave"`, `"bands": [1000, 7000]` e una soglia fra il
   fondo e il più debole dei suoni veri (Zenless: 0,25; `tune` prova da 0,2 a 0,5).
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
