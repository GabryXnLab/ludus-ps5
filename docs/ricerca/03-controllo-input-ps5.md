# Ludus 03 — Controllo input e ciclo di vita della PS5 via chiaki-ng

Stato: ricerca del 2026-10-30. Sorgente letto: `streetpea/chiaki-ng` branch `main`, commit `c8bea26` (2026-10-09), clone superficiale: **non è il tag 1.10.0** ma lo segue da vicino; i numeri di riga vanno riverificati sul tag in uso prima di scrivere una patch. Convenzione: `file:riga` = repo chiaki-ng a quel commit. Cosa non è verificato è marcato **[NV]**.

## 1. Lo stato del controller in libchiaki e la frequenza di invio

**Struttura** (`lib/include/chiaki/controller.h:52-73`, `ChiakiControllerState`):
- `uint32_t buttons`: maschera di bit (`controller.h:15-33`): CROSS=1<<0, MOON, BOX, PYRAMID, DPAD_LEFT/RIGHT/UP/DOWN (bit 4-7), L1, R1, L3, R3, OPTIONS, SHARE, TOUCHPAD, PS (bit 15). L2/R2 come bit analogici 16/17 (`controller.h:37-42`) ma il valore vero è in `l2_state`, `r2_state` (`uint8_t`, 0-255).
- `int16_t left_x, left_y, right_x, right_y`: -32768..32767, 0 = centro. Il segno di Y in chiaki: su = negativo (la tastiera mette `-0x7fff` per "su", `gui/src/streamsession.cpp:950,962`).
- `touches[2]` (`ChiakiControllerTouch`: `x,y uint16`, `id int8`, -1 = sollevato), `touch_id_next`.
- `float gyro_x/y/z, accel_x/y/z, orient_x/y/z/w` (giroscopio, accelerometro, quaternione).
- `chiaki_controller_state_set_idle()` azzera tutto (`controller.h:75`); `chiaki_controller_state_or()` unisce due stati (`lib/src/controller.c:114-122`): bottoni in OR, L2/R2 con `MAX`, **levette con `MAX_ABS` per asse**. Conseguenza: un agente virtuale e un DualSense reale connessi insieme si mescolano; con il reale a riposo non interferisce.

**Dentro la console** arrivano due canali distinti su Takion (UDP), entrambi prodotti da `lib/src/feedbacksender.c`:
1. **Feedback state** (`feedback_sender_send_state`, `feedbacksender.c:138-158`): levette + gyro/accel/orient. Il pacchetto non contiene bottoni né grilletti.
2. **Feedback history** (`feedbacksender.c:11-24, 175-210`): eventi con valori assoluti per bottoni, L2/R2 (0..255, `lib/include/chiaki/feedback.h:53-55`) e touchpad (`feedback.h:62`). Non viene confermato dalla console, quindi viene ritrasmesso: gli ultimi 8 eventi in ogni pacchetto (`FEEDBACK_HISTORY_RESEND_EVENT_COUNT`, riga 15) e il pacchetto più recente ripetuto a +20/50/100/200 ms (`feedbacksender.c:23`).

**Frequenza di invio**: non è un clock fisso.
- Il thread dorme su una condition variable e si sveglia a ogni `chiaki_feedback_sender_set_controller_state` (`feedbacksender.c:93`, cond check righe 225-230). Lo stato viene mandato solo se levette/gyro sono cambiate (`controller_state_equals_for_feedback_state`, `feedbacksender.c:116-136, 281-288`).
- Se non cambia nulla, keepalive ogni **200 ms** (`FEEDBACK_STATE_TIMEOUT_MAX_MS`, riga 9; `send_feedback_state = now - last >= MAX`, riga 272).
- Il minimo da 8 ms è dichiarato ma **non implementato** (`#define ..._MIN_MS 8` riga 8; `// TODO: FEEDBACK_STATE_TIMEOUT_MIN_MS` riga 281). Quindi il rate effettivo = rate degli eventi in ingresso, senza limitatore.
- Chi chiama: ogni evento SDL (`Controller::StateChanged` → `StreamSession::SendFeedbackState`, `streamsession.cpp:1174, 1274-1322`) fonde tutte le sorgenti (controller SDL, Steam Deck, tastiera, touch, dpad-touch) e chiama `chiaki_session_set_controller_state` (`lib/src/session.c:339-349`). Il pad SDL imposta i valori in `Controller::HandleAxisEvent` (`gui/src/controllermanager.cpp:581-606`): `left_x = event.value` direttamente (int16 pieno, nessuna dead-zone né curva in chiaki: le applica il gioco); i grilletti `value >> 7`.
- Il video è al massimo 60 fps (`ChiakiConnectVideoProfile.max_fps`, `lib/include/chiaki/session.h:48-55`); un gioco legge i pad al più a ogni frame, quindi **inviare le levette sopra ~60-120 Hz non porta benefici** (inferenza **[NV]**, dipende dal gioco).

**Latenza input→console**: nessuna misura pubblicata che sia riuscito a verificare. Il trasporto locale è un UDP singolo (pochi ms in LAN cablata); il costo dominante di Remote Play è encode+decode+rete sul video, non l'invio dell'input. Valori in giro (≈100 ms di baseline di Remote Play, commento utente su Chiaki 2020, https://www.gamingonlinux.com/2020/04/open-source-ps4-remote-play-client-chiaki-major-release-up-with-va-api-support/) sono aneddotici **[NV]**. Per Ludus va misurata: LED/bagliore in un gioco di test o contatore frame, con timestamp di invio nel log (vedi §6).

Altri client: pyremoteplay manda lo stato levette con lo stesso schema (evento + keepalive: `STATE_INTERVAL_MAX 0.200`, `stick()` accetta float -1..1, `button(name, "tap", delay=0.1)`; coda eventi `MAX_EVENTS=5`) — https://github.com/ktnrg45/pyremoteplay/blob/master/pyremoteplay/controller.py.

## 2. Strade per iniettare input

### 2a. Fork/patch di chiaki-ng con socket locale
- **Punto di innesto**: `StreamSession::SendFeedbackState` (`streamsession.cpp:1274`) fonde già gli stati con `chiaki_controller_state_or`. Basta un `ChiakiControllerState agent_state` in più, aggiornato da un `QLocalServer` (socket Unix) o `QUdpSocket` e fuso con la stessa OR (come `keyboard_state`, righe 515-520 e 937-981). ~80-150 righe C++/Qt.
- Latenza: la minima possibile (1 hop in-process, nessun passaggio per il kernel). Fedeltà: int16 pieno, float gyro, touchpad, L2/R2 8 bit; anche eventi "snapshot atomico" di tutte le tracce (azioni simultanee senza race).
- Robustezza: il socket sta fuori dal gioco; indipendente dai device del sistema (nessuna dipendenza da udev/hidraw nel Flatpak).
- Manutenzione: **alta**. `streamsession.cpp` cambia spesso; il Flatpak ufficiale (`io.github.streetpea.Chiaki4deck`) non contiene la patch, quindi serve un build proprio (vedi `scripts/flatpak/io.github.streetpea.Chiaki4deck.yaml` + `CONTRIBUTOR_GUIDE.md`) e rebase a ogni release. Una patch tutto-o-niente rebasabile con uno script riduce il rischio.
- Alternativa senza fork: usare **libchiaki come libreria** (vedi 2c).

### 2b. Controller virtuale a livello kernel
**uinput gamepad generico** (consigliato come primo tentativo):
- chiaki-ng non legge hidraw direttamente: usa **SDL2 GameController** (`gui/src/controllermanager.cpp:140-151`, `SDL_GameControllerOpen` riga 376; hint HIDAPI PS4/PS5 rumble). Qualsiasi dispositivo che SDL riconosce come gamepad con mappatura funziona: un uinput con VID/PID Xbox 360 (`045e:028e`) ottiene la mappatura integrata di SDL.
- Fedeltà: `ABS_X/Y/RX/RY` int16 → `SDL_CONTROLLERAXISMOTION` → `left_x = event.value` (`controllermanager.cpp:590-602`): **nessuna perdita** rispetto a un pad vero; trigger 0..32767 → `>>7`. Niente gyro/touchpad (non servono).
- Latenza: kernel evdev → SDL → Qt → feedback sender, ordine di 1 ms **[NV]**; accettabile.
- Hot-plug gestito (`AvailableControllersUpdated` → `StreamSession::UpdateGamepads`, `streamsession.cpp:1140-1207`): il pad può nascere dopo l'avvio dello stream.
- `SDL_HINT_JOYSTICK_ALLOW_BACKGROUND_EVENTS=1` è già impostato (`controllermanager.cpp:149`): gli eventi arrivano anche senza focus finestra (importante su Hyprland senza input).
- Permessi: serve `/dev/uinput` scrivibile dall'utente dell'agente (udev rule + gruppo `input`; NixOS: `hardware.uinput.enable = true` **[NV]**). **[corretto 2026-10-30]** `hardware.uinput.enable` carica il modulo `uinput`, crea il gruppo **`uinput`** (non `input`) e aggiunge la regola udev `KERNEL=="uinput", MODE="0660", GROUP="uinput"` (`nixpkgs/nixos/modules/hardware/uinput.nix:8-18`): l'utente va messo nel gruppo `uinput`. Il tuo `/dev/uinput` esiste già.
- Rischio: tutti i pad connessi si fondono (`MAX_ABS`), quindi un DualSense reale a riposo non disturba ma se sporco di drift sì.
- Riferimento: Sunshine usa la stessa idea con la libreria **inputtino** (uinput/uhid, binding Python e Rust) — https://github.com/games-on-whales/inputtino ; README uhid: https://github.com/games-on-whales/inputtino/blob/stable/src/uhid/README.adoc .

**DualSense emulato via UHID (driver `hid_playstation`)**:
- Il dispositivo UHID viene preso da `hid-playstation` "come un DualSense USB" ed espone pad, sensori di moto e touchpad come tre `/dev/input/event*` (inputtino README sopra). Il driver richiede il feature report di calibrazione `0x05` (41 byte), `0x09` pairing, `0x20` firmware, e verifica la calibrazione (commit che rifiuta denominatori zero) — https://cos.googlesource.com/third_party/kernel/+/00c059b5e633ba65a380fed13ae9d1d3503be953/drivers/hid/hid-playstation.c ; la risposta ai report si implementa su `UHID_GET_REPORT`.
- Vantaggio: gyro e touchpad accessibili, e chiaki-ng riconoscerebbe un "DualSense" (`IsDualSense`, `controllermanager.cpp:888`) e attiverebbe percorsi DualSense (LED, trigger adattivi, haptics): **svantaggio**, perché con un finto DualSense il codice proverà a mandargli output report (`SDL_GameControllerSendEffect`, righe 778-850) e l'audio haptics (`WaitHaptics`, `streamsession.cpp:1210`). Va gestito, o conviene non emulare.
- Complessità e rischio: alta; SDL in HIDAPI apre anche l'hidraw e interroga i report. **Nessun vantaggio** per Ludus rispetto a uinput finché non servono gyro/touchpad. `/dev/uhid` è root-only per default (udev rule + modulo `uhid`, inputtino README).

**Flatpak** (`scripts/flatpak/io.github.streetpea.Chiaki4deck.yaml:11-31`): `finish-args` include `--device=all` (tutti i `/dev`, quindi `/dev/input/event*`, `/dev/hidraw*`), `--allow=bluetooth`, `--socket=wayland`, `--share=network`, `--share=ipc`, `--socket=fallback-x11`. Non servono portali per i pad. Il rilevamento hotplug di SDL dentro il sandbox (udev vs inotify su `/dev/input`) è **da collaudare** [NV]. Un socket Unix per la 2a fuori dal sandbox richiede `--filesystem=xdg-run/ludus` (override: `flatpak override --user --filesystem=xdg-run/ludus io.github.streetpea.Chiaki4deck`).
- **Gotcha uinput**: se SDL non riconosce il device, si può forzare con `SDL_GAMECONTROLLERCONFIG` passato via `flatpak run --env=...` **[NV]**; SDL permette anche joystick virtuali interni (`SDL_JoystickAttachVirtual`, https://raw.githubusercontent.com/libsdl-org/SDL/SDL2/include/SDL_joystick.h) ma solo nello stesso processo, quindi non servono qui.

### 2c. Client Remote Play headless alternativo
- **pyremoteplay** (https://github.com/ktnrg45/pyremoteplay): CLI senza GUI (`pyremoteplay <IP>`; 5-10 % CPU, ~50 MB), registrazione `--register`, API Python per audio/video e controller, PS4 e PS5, accensione/spegnimento dall'API; "emula un DualShock". Pro: stick come float -1..1, nessuna GUI/Wayland. Contro: Python, decodifica video su CPU, "audio stutters" tra i problemi noti, manutenzione più lenta di chiaki-ng, supporto a nuove versioni di protocollo PS5 **[NV]**.
- **libchiaki** come libreria C: `chiaki_session_set_controller_state()` (`lib/src/session.c:339`), `chiaki_session_set_video_sample_cb()` (`session.h:309`) → i frame H.264/HEVC arrivano come NAL; il decoder lo scrivi tu. Serve anche la registrazione (`registkey`, `morning`). È la via più "pulita" per un agente che non vuole la GUI (e per registrare frame+input, §6), ma richiede binding Rust/Python e di riscrivere la UI di sessione (PIN login, reconnect). Costo di sviluppo alto; manutenzione dipende da libchiaki, che cambia più lentamente del GUI.
- **chiaki-cli**: nel binario GUI sono esposti solo `discover` e `wakeup` (più `list` e `stream`) (`gui/src/main.cpp:53-61`); `stream` della GUI apre sempre la finestra (`RunStream`, righe 325-329). Non esiste un modo headless puro.

### 2d. xdotool / ydotool / wtype
Solo tastiera e mouse: la tastiera mappa le levette a **8 direzioni binarie ±0x7fff** (`streamsession.cpp:940-981`) e L2/R2 a 0/0xff. Niente analogico né sfumature: scartato per Ludus. Utile solo per menu (comando `ydotool` su Wayland) e per accendere chiaki-ng.

### Confronto

| Strada | Latenza | Analogico | Robustezza | Manutenzione |
| :--- | :--- | :--- | :--- | :--- |
| 2a patch + socket | minima | int16, gyro, touch | alta (nessun device) | alta (build proprio) |
| 2b uinput (Xbox 360) | ~1 ms [NV] | int16 pieno | media-alta (permessi, hotplug nel Flatpak da provare) | **bassa** (nessuna patch) |
| 2b UHID DualSense | ~1 ms [NV] | int16 + gyro/touch | bassa (finto DualSense attiva codice DualSense) | media |
| 2c headless (pyremoteplay/libchiaki) | minima | float/int16 | media (decoder e reconnect da scrivere) | media-alta |
| 2d xdotool | ~1 ms | **solo 8 direzioni** | alta | bassa |

## 3. Ciclo di vita

**Sveglia PS5 dal riposo**: sì, ma i comandi sono di libchiaki, non di `--registkey` GUI.
- `chiaki wakeup -5 -h <IP> -r <REGISTKEY>` (`cli/src/wakeup.c:12-26, 64-90`; `-h` host, `-r` chiave in chiaro di max 8 caratteri, `--ps5` default). **[confermato 2026-10-30: `https://raw.githubusercontent.com/streetpea/chiaki-ng/main/cli/src/wakeup.c` righe 18-21, limite 8 caratteri riga 80]** Nel Flatpak: `flatpak run io.github.streetpea.Chiaki4deck wakeup -5 -h LAN_IP -r '<key>'` (stesso uso dello script `gen-launcher.sh`, righe 113-156).
- `discover -h <IP>` stampa `State: ready|standby` (`cli/src/discover.c`; stati `CHIAKI_DISCOVERY_HOST_STATE_READY/STANDBY`, `lib/include/chiaki/discovery.h:46-48`; porta UDP **9302** per PS5, 987 per PS4, `discovery.h:24-26`, porte locali 9303-9319). **[confermato 2026-10-30: `discover.c:61` stampa `State: ` + `chiaki_discovery_host_state_string()`, il testo esatto va letto dall'output su `ludus-pc`; `discovery.h:24-26,47-48`; `cli/src/main.c:60-62` ha solo `discover` e `wakeup`]** Per Ludus: polling di `discover` (1 s) finché `ready`, come fa lo script ufficiale (`scripts/gen-launcher.sh:113-156`, doc https://github.com/streetpea/chiaki-ng/blob/main/docs/setup/automation.md ).
- Prerequisiti PS5: `Settings -> System -> Remote Play -> Enable Remote Play` e `System -> Power Saving -> Features Available in Rest Mode -> Stay Connected to the Internet` + `Enable Turning on PS5 from Network` (`docs/setup/configuration.md:5-38`; conferma Sony per la parte rest mode: https://www.playstation.com/en-us/support/hardware/playstation-remote-play-on-psportal/ ). La console deve essere in **riposo o accesa**, mai spenta del tutto.
- La `registkey` si legge dal profilo salvato dopo la registrazione (non si deduce dal nickname via CLI; per `stream` con nickname la chiave viene letta dalle impostazioni, `main.cpp:206-226`).

**Connessione senza GUI manuale**:
- `chiaki-ng [--profile P] [--exit-app-on-stream-exit] [--fullscreen|--zoom|--stretch] [--dualsense] [--passcode NNNN] stream <nickname> <host>` (`gui/src/main.cpp:134-175, 200-292`). `--passcode` (4 cifre) inserisce da solo il PIN di login (righe 174-175, 262-276); in alternativa `--registkey/--morning` per connettersi senza profilo salvato (righe 227-249). **[confermato 2026-10-30, `https://raw.githubusercontent.com/streetpea/chiaki-ng/main/gui/src/main.cpp:150-175`: opzioni `profile`, `exit-app-on-stream-exit`, `registkey`, `morning`, `fullscreen`, `dualsense`, `zoom`, `stretch`, `passcode`; comandi `stream`, `list` e, con `CHIAKI_ENABLE_CLI`, `discover`/`wakeup`; nessuna opzione per zero-copy o per nascondere la finestra]** Non esiste `--autoconnect`; l'**Auto Connect** è un'impostazione della GUI (`Settings::GetAutoConnectHost`, `settings.cpp:810`, doc `configuration.md:344-348`) per una sola console.
- La finestra serve comunque (Qt/Wayland). **Non ho trovato** flag che la nascondano; si evita solo con la strada 2c.
- Opzione `zero-copy`: non è una opzione di riga di comando in `main.cpp`; è un'impostazione del decoder (`Settings`) **[NV]**.

**Rilevare lo stato**: `discover` (sopra) per stand-by/acceso/non raggiungibile. In sessione, la fine è segnalata con `ChiakiQuitReason` (`lib/include/chiaki/session.h:96-110`): `STOPPED`, `SESSION_REQUEST_RP_IN_USE` (console già impegnata da un altro client), `RP_CRASH`, `STREAM_CONNECTION_REMOTE_DISCONNECTED`, `..._REMOTE_SHUTDOWN` (la console si è spenta/addormentata). La GUI resta su un errore; con `--exit-app-on-stream-exit` il processo esce (codice di uscita utilizzabile da un supervisore **[NV]**). **[corretto 2026-10-30]** L'opzione vale **solo senza `stream`**: `main.cpp:192` la passa a `RunMain`, mentre `RunStream` (`main.cpp:325-329`) costruisce `QmlMainWindow(connect_info)` che chiama `init()` col valore predefinito `false` (`qmlmainwindow.cpp:2533-2540`, `qmlmainwindow.h:196`). Con `stream <nick> <host>` a fine sessione la GUI torna alla vista principale (`StreamView.qml:1224-1245`, `closeTimer` dopo un errore) e il **processo resta vivo**; il collegamento `SessionQuit → quit()` sta in `qmlmainwindow.cpp:5181-5182`. `app.exec()` non dà un codice per motivo di fine. Per F1.6: la caduta si riconosce dai frame (nessun frame per 3 s) o dal log di chiaki-ng, e il supervisore chiude il processo da sé. In alternativa `--exit-app-on-stream-exit` senza `stream`, con Auto Connect nelle impostazioni (una sola console), da provare su `ludus-pc`. **[misurato su `ludus-pc` 2026-10-30 22:50]** Flatpak `io.github.streetpea.Chiaki4deck` 1.10.0: il `--help` (serve `QT_QPA_PLATFORM=offscreen` fuori dalla sessione grafica, altrimenti Qt non parte) elenca esattamente le opzioni sopra e i comandi `stream, list, discover, wakeup`. `discover -h LAN_IP` stampa su **stdout** righe col prefisso di log: `[I] State:                             ready`, poi `System Version: 14200007`, `Host Name: PS5-563`, `Host Type: PS5`, `Host ID`; il parser di `ludus-life` toglie il prefisso `[I]` (test `parse_uscita_vera_chiaki_1_10`). Tempo di un `discover` con la PS5 accesa: 0,38-0,41 s (3 prove). PipeWire e `pw-cat` 1.6.6, Hyprland 0.55.4. Sessione grafica oggi: **SDDM** (`display-manager.service`) → `start-hyprland` → `Hyprland --watchdog-fd 4`, nessun greetd; `/dev/uinput` è `root:root 0660` con ACL (uaccess) e l'utente non è nel gruppo `uinput`.

**Riconnessione dopo cadute**: nessuna automatica per sessione locale nella GUI (`QmlBackend` riconnette solo il flusso PSN, `psn_reconnect_tries`, `qmlbackend.cpp:351-404`). Ludus deve fare il supervisor: processo chiaki → `discover` → wakeup se `standby` → rilancio `stream` con backoff. Il controller virtuale (uinput) sopravvive al riavvio di chiaki.

**Sessione grafica senza login a mano** (NixOS + Hyprland):
- greetd con `initial_session` verso Hyprland (autologin al boot, schermata di login dopo il logout) — https://discourse.nixos.org/t/autologin-hyprland/38159 ; con UWSM: `uwsm start hyprland-uwsm.desktop`; Hyprland recente avvisa se non è avviato da `start-hyprland` (https://github.com/hyprwm/Hyprland/discussions/12661). Opzione esatta da verificare nel manuale NixOS **[NV]**. **[corretto 2026-10-30]** `initial_session` non è un'opzione NixOS dichiarata: è una chiave TOML libera dentro `services.greetd.settings` (`services.greetd.settings.initial_session = { command = …; user = …; }`), riconosciuta dal modulo (`nixpkgs/nixos/modules/services/display-managers/greetd.nix:27,55-59`, ramo nixos-unstable). `start-hyprland`: nel ramo main di Hyprland c'è la cartella `start/` (`start/src/main.cpp`) e il file `systemd/hyprland-uwsm.desktop`; la pagina della wiki su systemd/UWSM dà 404, quindi il comando di avvio esatto va letto sul binario installato su `ludus-pc`.
- Poi un servizio utente systemd (`graphical-session.target`) o `exec-once` di Hyprland per lanciare supervisor + chiaki-ng.
- **Wake-on-LAN del PC**: già disponibile dal router MikroTik (come descritto nel brief); il flusso completo è WOL → boot → autologin → servizio Ludus → `wakeup` PS5 → `stream`.

## 4. Limiti del Remote Play PS5

- **Fonte primaria Sony povera**: la pagina PS Portal non elenca giochi non supportati né HDCP; indica 15 Mbps consigliati, accesso con lo stesso account e che la PS5 deve aver fatto login di recente (https://www.playstation.com/en-us/support/hardware/playstation-remote-play-on-psportal/).
- Giochi/app: titoli che richiedono periferiche (PS VR/VR2, PS Camera) non sono compatibili; i giochi in cloud streaming (PS Plus Premium) non vanno via Remote Play; il menu "Compatibility Notices" del gioco può dire "Remote Play supported" ma l'assenza non implica il contrario — fonti terze, **[NV]** (risultati di ricerca generici, non Sony).
- **HDCP/DRM**: nessuna fonte affidabile che confermi lo schermo nero per le app video; le guide parlano di HDCP soprattutto per le schede di cattura e dicono che app come Netflix/Disney+ possono essere bloccate per DRM **[NV, da collaudare con le app reali sulla PS5]**. Resta una verifica empirica per Ludus: avviare l'app video e guardare lo stream.
- Remote Play non funziona durante Share Play/Share Screen **[NV]** (fonti terze).
- **Schermata di login/PIN**: chiaki-ng gestisce il "Login PIN" a 4 cifre della console (log `Ctrl requested Login PIN`, `docs/setup/automation.md` esempio di output). Con `--passcode` o il campo "Console Pin" in registrazione (`configuration.md:126`) lo invia in automatico. Se la console è su una schermata di scelta utente, il Remote Play non parte finché l'utente non è collegato: quindi la console deve avere l'utente sempre loggato (impostazione "Quando si accende, accedi automaticamente" **[NV]**).
- Una sola sessione Remote Play alla volta (`SESSION_REQUEST_RP_IN_USE`, `session.h:100`).
- Bug noti del client (non limiti Sony): regressioni HDR/Vulkan AMD con schermo nero in 1.9.4 (issue #526 — https://github.com/streetpea/chiaki-ng/issues/526 ) — la CPU del PC è una APU Ryzen 2400G (Vega), quindi la combinazione decoder/HDR va collaudata.

## 5. Rappresentare le levette per un agente AI

**Principi** (da applicare lato esecutore, non lato modello):
- **Coordinate polari**: l'agente esprime `(angolo θ in gradi, intensità r in [0,1])` per stick. Esecutore: `x = round(32767·r·cosθ)`, `y = round(32767·r·sinθ)`, con r clampato a 1 (disco inscritto: oltre ±32767 per asse il vettore è fuori dal cerchio). Cronus usa lo stesso schema: `set_polar(stick, angolo 0..359, raggio)` — https://guide.cronus.support/gpc/gpc-scripting-polar-constants e https://guide.cronus.support/gpc/gpc-scripting-device-functions .
- **Zona morta e curva per gioco**: i giochi applicano la propria dead-zone e curva di risposta; per ottenere un movimento lineare l'esecutore pre-compensa `r' = dz + (1-dz)·f(r)` con parametri per gioco/asse (valori tipici 0,1-0,25 **[NV]**, vanno misurati). Profilo = file per gioco con `deadzone`, `curve`, `gain_deg_per_s`.
- **Piano a bassa frequenza → chunk ad alta frequenza**: il LLM (0,5-5 Hz) produce primitive; un esecutore a **60-125 Hz** (un tick per frame video, §1) interpola e invia ogni tick (anche invariato: il keepalive di chiaki è 200 ms, ma meglio ripetere lo stato attuale). Pratica analoga all'action chunking nei lavori di imitazione/robotica (ACT) **[NV]**.
- **Primitive minime** (tutte parametriche su durata, con easing opzionale):
  - `hold(stick, θ, r, dur)`
  - `ramp(stick, θ, r0→r1, dur)`
  - `arc(stick, θ0→θ1, r, dur)` / `circle(stick, r, dur, cw)`
  - `flick(stick, θ, r, dur_ms, then=return)`: impulso breve (es. camera 90°)
  - `tap/press/release(bottone, dur)`, `trigger(L2|R2, 0..1, dur, ramp)`
  - `wait(dur)`, `until(cond)` solo a livello di orchestratore, non nel tick.
- **Concorrenza**: modello a **tracce** (timeline): una traccia per `ls`, `rs`, `l2`, `r2`, `buttons`; ogni traccia è una lista di segmenti con `t0`, `dur`, primitiva. L'esecutore valuta tutte le tracce a ogni tick e invia **un solo snapshot atomico** (stessa logica della struttura `ChiakiControllerState`). Nuovi segmenti sostituiscono (`override`) o si accodano (`queue`) per traccia.
- **Formato testuale** proposto (ispirato a libTAS e Cronus, sotto), una riga JSON per segmento:

```
{"t":0.00,"track":"ls","op":"hold","theta":90,"r":1.0,"dur":1.5}
{"t":0.50,"track":"rs","op":"arc","theta":[200,260],"r":0.6,"dur":0.8}
{"t":1.20,"track":"btn","op":"tap","btn":"cross","dur":0.08}
{"t":1.20,"track":"r2","op":"ramp","from":0,"to":1,"dur":0.3}
```
  e un registro per tick a 60 Hz `{"f":N,"ls":[x,y],"rs":[x,y],"l2":..,"r2":..,"btn":0xNNNN}` per replay/dataset.

**Formati esistenti da cui prendere spunto**:
- **libTAS `.ltm`**: tar.gz con `config.ini`, `inputs`, `annotations.txt`; una riga per frame che inizia con `|`; controller: `axis_lx:axis_ly:axis_rx:axis_ry:trig_l:trig_r:bottoni`, assi int16 in decimale (es. `|C1-3977:-89:0:0:0:0:A..............`) — https://tasvideos.org/EmulatorResources/LibTAS/LTMFormat e https://clementgallet.github.io/libTAS/guides/format . Ottimo per il log per tick (stessa semantica del tuo int16).
- **Cronus Zen / Titan Two (GPC)**: linguaggio per script di macro con `set_val`, `get_val`, `set_polar(angolo, raggio)`, `combo` temporizzati; guide https://guide.cronus.support/gpc/gpc-scripting-core-console-functions (le funzioni di wait/combo non verificate qui **[NV]**). Idea da copiare: **polari + combo = sequenze con tempo**.
- **pyremoteplay**: API float -1..1 (`controller.stick("left","x",v)`), con tap/press/release — già un'API a primitive (sopra).
- BizHawk `.bk2` e FCEUX `.fm2`: non verificati in questa ricerca **[NV]**; sono log per frame di input, stessa idea di libTAS.

**Calibrazione camera**: procedura per ogni gioco: (1) stato fermo; (2) `hold(rs, θ=0, r)` per `r ∈ {0.1,0.2,...,1.0}` e durata nota (es. 1 s); (3) misura la rotazione: o tramite un conteggio "giri completi" di 360° contando i frame fino alla scena identica (hash di frame) o optical flow su un marker; (4) ricavare `deg/s(r)` e inversa per `r(deg/s)` (la curva spesso è non lineare/accelerata); (5) ripetere per sensibilità del gioco, FOV, mira vs libero; salvare nel profilo. Verifica incrociata con la dead-zone (soglia minima di `r` con rotazione ≠ 0). L'orientamento di Y e l'inversione sono impostazioni del gioco.

## 6. Registrare un umano col DualSense insieme al video

chiaki-ng **non registra** input né video (nessun riferimento in `gui/src` ai file di log degli input; il video va al decoder via `chiaki_session_set_video_sample_cb`, `streamsession.cpp:581-585`). Strade, in ordine di fedeltà temporale:

1. **Patch minima di log** (stessa strategia di 2a): in `StreamSession::SendFeedbackState` (`streamsession.cpp:1274-1322`) scrivere su file `{t_us: chiaki_time_now_monotonic_us(), state}` (`lib/include/chiaki/time.h:14`, clock monotono), e nel callback video (`chiaki_ffmpeg_decoder_video_sample_cb`) scrivere `{t_us, frame_index}`; i frame del decoder portano `frame_index_cur/prev` (`lib/include/chiaki/videoreceiver.h:28-30`). Stesso clock per input e frame: allineamento esatto *lato client*. Lo stato loggato è quello **fuso** inviato alla console. È la strada con il minimo errore. Costo: un patch ~50 righe da mantenere.
2. **Senza patch**: leggere il DualSense reale su evdev (`/dev/input/event*`) con `EVIOCSCLOCKID`=`CLOCK_MONOTONIC` e registrare lo schermo con PipeWire/OBS (timestamp PTS del video). Va allineato a posteriori (offset costante da calibrare con un evento sincronizzante: premere un tasto che accende un indicatore sullo schermo). Il bias di ritardo encode+decode (decine di ms **[NV]**) è comune a tutti i frame. Il dataset deve salvare l'offset.
3. **Headless con libchiaki/pyremoteplay** (2c): lo stesso programma riceve i frame (con `frame_index`) e manda gli input: timestamp allineati by design. Più lavoro, ma è il formato giusto se l'agente poi gioca in modalità headless. Per un umano, il DualSense verrebbe letto dal programma (SDL) e inoltrato.

Nota: per i dataset di imitazione servono registrazioni a tick fisso (60 Hz): si ricampiona il log eventi sul clock dei frame (campiona l'ultimo stato prima di `t_frame`).

## Raccomandazione

**Strada scelta: uinput come controller virtuale (2b, Xbox 360 generico) con un esecutore a tracce a 60-125 Hz in un demone Ludus; patch di chiaki-ng (2a) solo come piano B e per il log di dataset (§6.1).**

Perché:
1. **Nessuna patch né build proprio**: chiaki-ng legge già i pad via SDL e copia `event.value` int16 in `left_x/right_x` (`controllermanager.cpp:590-602`); il Flatpak ufficiale ha `--device=all` (`io.github.streetpea.Chiaki4deck.yaml:16`) e SDL consente gli eventi in background (`controllermanager.cpp:149`). Gli aggiornamenti restano a costo zero.
2. **Fedeltà analogica piena**: tutto lo spettro circolare, due levette e L2/R2 in uno snapshot, quindi azioni simultanee e movimenti complessi senza race.
3. **Un solo punto di controllo**: chiaki-ng fonde i pad (`chiaki_controller_state_or`), la tastiera resta per i menu.
4. **Rischi da collaudare per primi** (nessuno verificato su ludus-pc): (a) che SDL dentro il Flatpak veda l'hotplug del device uinput; (b) latenza reale input→console con un test a timestamp (registro del demone vs. frame in cui il personaggio si muove); (c) permessi `/dev/uinput` per l'utente del servizio. Se (a) non funziona, passare a 2a (socket Unix) con rebase tutto-o-niente.
5. Ciclo di vita: supervisore Ludus = WOL del PC → greetd `initial_session` → Hyprland → servizio utente che chiama `discover`/`wakeup` e poi `chiaki-ng --exit-app-on-stream-exit --fullscreen --passcode … stream <nick> LAN_IP`, con backoff e rilettura di `State: ready`.
6. Per i dataset (§6) il log di sistema (evdev + OBS) basta per iniziare; passare alla patch di log solo se serve un allineamento al frame.

Non verificato: latenza end-to-end, comportamento HDCP/app video, hotplug nel Flatpak, opzioni NixOS esatte per greetd/uinput, numeri di riga sul tag 1.10.0.

## Fonti

Sorgente chiaki-ng (commit `c8bea26`, https://github.com/streetpea/chiaki-ng): `lib/include/chiaki/controller.h`, `lib/src/controller.c`, `lib/src/feedbacksender.c`, `lib/include/chiaki/feedback.h`, `lib/include/chiaki/session.h`, `lib/src/session.c`, `lib/include/chiaki/discovery.h`, `lib/include/chiaki/videoreceiver.h`, `lib/include/chiaki/time.h`, `gui/src/main.cpp`, `gui/src/streamsession.cpp`, `gui/src/controllermanager.cpp`, `gui/src/qmlbackend.cpp`, `gui/src/settings.cpp`, `cli/src/wakeup.c`, `cli/src/discover.c`, `scripts/gen-launcher.sh`, `scripts/flatpak/io.github.streetpea.Chiaki4deck.yaml`, `docs/setup/configuration.md`, `docs/setup/automation.md`.

Web:
- https://github.com/streetpea/chiaki-ng , issue https://github.com/streetpea/chiaki-ng/issues/526
- https://github.com/ktnrg45/pyremoteplay , https://github.com/ktnrg45/pyremoteplay/blob/master/pyremoteplay/controller.py
- https://github.com/games-on-whales/inputtino , https://github.com/games-on-whales/inputtino/blob/stable/src/uhid/README.adoc
- https://cos.googlesource.com/third_party/kernel/+/00c059b5e633ba65a380fed13ae9d1d3503be953/drivers/hid/hid-playstation.c
- https://raw.githubusercontent.com/libsdl-org/SDL/SDL2/include/SDL_joystick.h
- https://www.playstation.com/en-us/support/hardware/playstation-remote-play-on-psportal/
- https://tasvideos.org/EmulatorResources/LibTAS/LTMFormat , https://clementgallet.github.io/libTAS/guides/format
- https://guide.cronus.support/gpc/gpc-scripting-polar-constants , https://guide.cronus.support/gpc/gpc-scripting-device-functions , https://guide.cronus.support/gpc/gpc-scripting-core-console-functions
- https://discourse.nixos.org/t/autologin-hyprland/38159 , https://github.com/hyprwm/Hyprland/discussions/12661
- https://www.gamingonlinux.com/2020/04/open-source-ps4-remote-play-client-chiaki-major-release-up-with-va-api-support/ (commento utente, aneddotico)
