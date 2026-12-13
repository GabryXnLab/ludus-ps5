"""F0.4: lettore SDL2 da lanciare DENTRO il Flatpak di chiaki-ng, con la stessa libSDL2 dell'app.

Il Flatpak non vede la home: lo script arriva da stdin (`flatpak run --command=python3 <app> - S`).
Stampa una riga JSON per evento (aggiunta/rimozione pad, assi e tasti del GameController e del
joystick grezzo) per S secondi; il confronto con la sequenza lo fa `pad_probe.py --confronta`.
"""

import ctypes
import json
import sys
import time

sdl = ctypes.CDLL("/app/lib/libSDL2-2.0.so.0")
sdl.SDL_GetTicks.restype = ctypes.c_uint32
sdl.SDL_GameControllerOpen.restype = ctypes.c_void_p
sdl.SDL_GameControllerName.restype = ctypes.c_char_p
sdl.SDL_GameControllerName.argtypes = [ctypes.c_void_p]
sdl.SDL_JoystickOpen.restype = ctypes.c_void_p
sdl.SDL_JoystickNameForIndex.restype = ctypes.c_char_p
sdl.SDL_GetError.restype = ctypes.c_char_p

JOYAXIS, JOYBUTTONDOWN, JOYBUTTONUP, JOYADDED, JOYREMOVED = 0x600, 0x603, 0x604, 0x605, 0x606
CAXIS, CBUTTONDOWN, CBUTTONUP, CADDED, CREMOVED = 0x650, 0x651, 0x652, 0x653, 0x654
INIT_JOYSTICK, INIT_GAMECONTROLLER = 0x200, 0x2000


def scrivi(**kw):
    kw["t_ms"] = round(time.monotonic() * 1000, 1)
    print(json.dumps(kw), flush=True)


def main():
    durata = float(sys.argv[1]) if len(sys.argv) > 1 else 10.0
    # Senza finestra SDL scarta gli eventi dei pad se l'app non ha il fuoco.
    sdl.SDL_SetHint(b"SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS", b"1")
    if sdl.SDL_Init(INIT_JOYSTICK | INIT_GAMECONTROLLER) != 0:
        scrivi(e="errore", msg=sdl.SDL_GetError().decode())
        return
    ver = (ctypes.c_uint8 * 3)()
    sdl.SDL_GetVersion(ver)
    scrivi(e="pronto", sdl=".".join(map(str, ver)), pad_iniziali=sdl.SDL_NumJoysticks())
    ev = (ctypes.c_uint8 * 64)()
    aperti = []
    fine = time.monotonic() + durata
    while time.monotonic() < fine:
        if not sdl.SDL_WaitEventTimeout(ev, 50):
            continue
        tipo, which = struct_u32(ev, 0), struct_i32(ev, 8)
        if tipo == JOYADDED:
            nome = sdl.SDL_JoystickNameForIndex(which)
            scrivi(e="joy_aggiunto", indice=which, nome=(nome or b"").decode(),
                   controller=bool(sdl.SDL_IsGameController(which)))
            if sdl.SDL_IsGameController(which):
                aperti.append(sdl.SDL_GameControllerOpen(which))
            else:
                aperti.append(sdl.SDL_JoystickOpen(which))
        elif tipo == CADDED:
            scrivi(e="controller_aggiunto", indice=which)
        elif tipo in (JOYREMOVED, CREMOVED):
            scrivi(e="rimosso", tipo=hex(tipo), id=which)
        elif tipo in (JOYAXIS, CAXIS):
            scrivi(e="asse" if tipo == CAXIS else "joy_asse", id=which, asse=ev[12],
                   valore=struct_i16(ev, 16))
        elif tipo in (CBUTTONDOWN, CBUTTONUP, JOYBUTTONDOWN, JOYBUTTONUP):
            scrivi(e="tasto" if tipo in (CBUTTONDOWN, CBUTTONUP) else "joy_tasto", id=which,
                   tasto=ev[12], stato=ev[13])
    scrivi(e="fine")


def struct_u32(b, o):
    return int.from_bytes(bytes(b[o:o + 4]), "little")


def struct_i32(b, o):
    return int.from_bytes(bytes(b[o:o + 4]), "little", signed=True)


def struct_i16(b, o):
    return int.from_bytes(bytes(b[o:o + 2]), "little", signed=True)


main()
