# LAN — grammatica del testo (ARCHITETTURA §4.1)

Il testo LAN è ciò che l'LLM scrive e legge; il parser (in `ludusd`, gemello in `harness`) lo
trasforma nell'albero di `schemas/lan.schema.json`. Le coppie testo→albero di
`examples/valid/lan.jsonl` sono il riferimento dorato di entrambi i parser.

```ebnf
program   = action { NEWLINE action } ;          (* più righe → "sequence" *)
action    = press | trigger | stick | parallel | wait ;
press     = BUTTON [ ":" MS ] ;                   (* hold_ms predefinito 80 *)
trigger   = ( "L2" | "R2" ) UNIT MS ;
stick     = ( "L" | "R" ) motion ;
motion    = ANGLE [ ">" ANGLE ] UNIT MS           (* hold, o arc con ">" sull'angolo *)
          | ANGLE UNIT ">" UNIT MS                (* ramp d'intensità *)
          | "circle" UNIT MS ( "cw" | "ccw" )
          | "flick" ANGLE ;
parallel  = "[" track { ";" track } "]" ;
track     = [ "+" MS0 ] action ;                  (* ritardo dall'inizio del gruppo, 0 se assente *)
wait      = "wait" COND MS ;                      (* timeout scaduto = fallimento *)

BUTTON = "X" | "O" | "Q" | "T" | "L1" | "R1" | "L3" | "R3" | "UP" | "DN" | "LT" | "RT"
       | "OPT" | "PS" | "TP" ;                    (* LT/RT = croce sinistra/destra; Q = quadrato, T = triangolo *)
ANGLE  = numero in [0, 360) ;                     (* bussola: 0 = su, 90 = destra *)
UNIT   = numero in [0, 1] ;
MS     = intero in [1, 600000] ;   MS0 = intero in [0, 600000] ;
COND   = chiave ( "=" | "!=" ) valore ;           (* es. screen=ps5.home, screen!=game.* *)
```

Ambiguità risolta: `L 0>90 0.8 600` è un arco (il `>` è fra due angoli, seguono intensità e
durata); `L 45 0>1 300` è una rampa (il `>` è fra due intensità, segue solo la durata).
