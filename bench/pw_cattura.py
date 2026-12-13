"""F0.3: cattura PipeWire dello stream di chiaki-ng tramite il portale ScreenCast (xdph).

Apre una sessione del portale (il picker di xdph è sostituito da `xdph_picker.sh` solo finché
esiste il file segnale), poi `gst-launch-1.0 pipewiresrc` scrive i frame BGRx grezzi su stdout.
Stessa interfaccia di `latenza_input.Cattura` (prossimo/chiudi/conta).
"""

import secrets
import subprocess
import threading
import time

from jeepney import DBusAddress, MatchRule, new_method_call
from jeepney.bus_messages import message_bus
from jeepney.io.blocking import Proxy, open_dbus_connection

PORTALE = DBusAddress("/org/freedesktop/portal/desktop", bus_name="org.freedesktop.portal.Desktop",
                      interface="org.freedesktop.portal.ScreenCast")


class Portale:
    def __init__(self):
        self.conn = open_dbus_connection(bus="SESSION")
        self.mittente = self.conn.unique_name[1:].replace(".", "_")
        self.sessione = None

    def _chiama(self, metodo, firma, argomenti, opzioni):
        token = "ludus" + secrets.token_hex(4)
        percorso = f"/org/freedesktop/portal/desktop/request/{self.mittente}/{token}"
        regola = MatchRule(type="signal", interface="org.freedesktop.portal.Request", member="Response",
                           path=percorso)
        Proxy(message_bus, self.conn).AddMatch(regola)
        opzioni = dict(opzioni, handle_token=("s", token))
        with self.conn.filter(regola) as coda:
            self.conn.send_and_get_reply(new_method_call(PORTALE, metodo, firma, (*argomenti, opzioni)))
            codice, risultati = self.conn.recv_until_filtered(coda, timeout=30).body
        if codice != 0:
            raise SystemExit(f"portale: {metodo} rifiutato (codice {codice})")
        return risultati

    def apri(self):
        r = self._chiama("CreateSession", "a{sv}", (),
                         {"session_handle_token": ("s", "ludus" + secrets.token_hex(4))})
        self.sessione = r["session_handle"][1]
        # types=1 monitor; cursor_mode=1 nascosto: il cursore del proprietario non deve entrare nei frame
        self._chiama("SelectSources", "oa{sv}", (self.sessione,),
                     {"types": ("u", 1), "multiple": ("b", False), "cursor_mode": ("u", 1)})
        r = self._chiama("Start", "osa{sv}", (self.sessione, ""), {})
        nodo, prop = r["streams"][1][0]
        return nodo, {k: v[1] for k, v in prop.items()}


class CatturaPW:
    def __init__(self, regione, larghezza=1280, altezza=720):
        (self.x, self.y), (self.w, self.h) = (map(int, p.replace("x", ",").split(",")) for p in regione.split())
        self.L, self.A = larghezza, altezza
        self.portale = Portale()
        self.nodo, self.prop = self.portale.apri()
        caps = f"video/x-raw,format=BGRx,width={self.L},height={self.A}"
        self.proc = subprocess.Popen(
            ["gst-launch-1.0", "-q", "pipewiresrc", f"path={self.nodo}", "always-copy=true", "!",
             "videoconvert", "!", caps, "!", "fdsink", "fd=1", "sync=false"],
            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, bufsize=0)
        self.frame, self.t, self.conta = None, 0.0, 0
        self.cv = threading.Condition()
        threading.Thread(target=self._leggi, daemon=True).start()

    def _leggi(self):
        f, n, riga = self.proc.stdout, self.L * self.A * 4, self.L * 4
        vista = memoryview(bytearray(n))
        while True:
            letti = 0
            while letti < n:
                k = f.readinto(vista[letti:])
                if not k:
                    return
                letti += k
            t = time.monotonic()
            reg = b"".join(vista[(self.y + r) * riga + self.x * 4:(self.y + r) * riga + (self.x + self.w) * 4]
                           for r in range(self.h))
            with self.cv:
                # stesso campionamento di latenza_input.Cattura: i due confronti restano omogenei
                self.frame, self.t, self.conta = reg[::97], t, self.conta + 1
                self.cv.notify_all()

    def prossimo(self, dopo, timeout=1.0):
        fine = time.monotonic() + timeout
        with self.cv:
            while self.conta <= dopo:
                resto = fine - time.monotonic()
                if resto <= 0 or not self.cv.wait(resto):
                    return None
            return self.conta, self.t, self.frame

    def chiudi(self):
        self.proc.terminate()
        self.portale.conn.close()


if __name__ == "__main__":
    # prova senza PS5: apre la cattura e conta i frame per 5 s
    import sys
    c = CatturaPW(sys.argv[1] if len(sys.argv) > 1 else "0,0 1280x720")
    print("nodo", c.nodo, c.prop, flush=True)
    t0 = time.monotonic()
    time.sleep(5)
    print("frame in 5 s:", c.conta, "fps", round(c.conta / (time.monotonic() - t0), 1))
    c.chiudi()
