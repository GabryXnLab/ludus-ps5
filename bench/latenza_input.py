"""F0.5: latenza input→schermo. Il pad uinput di pad_probe.py preme D-pad destra/sinistra sulla
fila dei giochi della home PS5; wf-recorder cattura una regione dello stream di chiaki-ng e il primo
frame che cambia dà la latenza (risoluzione = intervallo fra frame, ~21 ms su ludus-pc).

Collaudo dichiarato: richiede LUDUS_COLLAUDO=1 e uno stream già aperto sull'uscita indicata.
Destra e sinistra si alternano: la posizione finale sulla home è quella iniziale.
  LUDUS_COLLAUDO=1 python3 latenza_input.py --uscita LUDUS --regione "10100,10120 1100x110" -n 20
Con --pipewire (F0.3) misura anche la cattura PipeWire del portale (pw_cattura.py) sulla stessa
pressione: la differenza appaiata pw−wf è la latenza in più della via PipeWire.
"""

import argparse
import json
import os
import subprocess
import threading
import time

from pad_probe import ABS_HAT0X, EV_ABS, EV_SYN, crea, evento, UI_DEV_DESTROY

import fcntl


class Cattura:
    def __init__(self, uscita, regione):
        self.w, self.h = map(int, regione.split()[1].split("x"))
        self.n = self.w * self.h * 4
        self.proc = subprocess.Popen(
            ["wf-recorder", "-y", "-o", uscita, "-g", regione, "-c", "rawvideo", "-x", "bgr0",
             "-m", "rawvideo", "-f", "/dev/stdout"],
            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        self.frame, self.t, self.conta = None, 0.0, 0
        self.cv = threading.Condition()
        threading.Thread(target=self._leggi, daemon=True).start()

    def _leggi(self):
        f = self.proc.stdout
        while True:
            b = f.read(self.n)
            if len(b) < self.n:
                return
            t = time.monotonic()
            with self.cv:
                # un byte ogni 97: basta a vedere lo spostamento del riquadro, costa poco in Python puro
                self.frame, self.t, self.conta = b[::97], t, self.conta + 1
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


def diversi(a, b, soglia):
    # rumore di compressione dello stream: conta solo i campioni cambiati di più di 24 livelli
    return sum(1 for x, y in zip(a, b) if abs(x - y) > 24) / len(a) > soglia


def main():
    if os.environ.get("LUDUS_COLLAUDO") != "1":
        raise SystemExit("input alla PS5 vera: serve LUDUS_COLLAUDO=1 (collaudo dichiarato)")
    ap = argparse.ArgumentParser()
    ap.add_argument("--uscita", default="LUDUS")
    ap.add_argument("--regione", default="10100,10120 1100x110")
    ap.add_argument("-n", type=int, default=20)
    ap.add_argument("--soglia", type=float, default=0.02, help="frazione di campioni cambiati")
    ap.add_argument("--pausa", type=float, default=1.5, help="secondi di quiete fra due pressioni")
    ap.add_argument("--pipewire", action="store_true", help="anche la cattura PipeWire del portale")
    ap.add_argument("--regione-pw", default="100,120 1100x110", help="la stessa regione, in coordinate dell'uscita")
    a = ap.parse_args()

    caps = {"wf": Cattura(a.uscita, a.regione)}
    if a.pipewire:
        from pw_cattura import CatturaPW
        caps["pw"] = CatturaPW(a.regione_pw)
    inizio = time.monotonic()
    fd = os.open("/dev/uinput", os.O_WRONLY | os.O_NONBLOCK)
    risultati = []
    try:
        crea(fd)
        time.sleep(4)  # hotplug in chiaki-ng (~120 ms in F0.4) e cattura a regime
        for i in range(a.n):
            time.sleep(a.pausa)
            basi = {k: c.prossimo(c.conta) for k, c in caps.items()}
            if None in basi.values():
                raise SystemExit("nessun frame dalla cattura")
            verso = 1 if i % 2 == 0 else -1
            lat = {}
            t0 = time.monotonic()
            fili = [threading.Thread(target=primo_cambio, args=(caps[k], basi[k], t0, a.soglia, lat, k))
                    for k in caps]
            for f in fili:
                f.start()
            evento(fd, EV_ABS, ABS_HAT0X, verso)
            evento(fd, EV_SYN, 0, 0)
            time.sleep(0.06)
            evento(fd, EV_ABS, ABS_HAT0X, 0)
            evento(fd, EV_SYN, 0, 0)
            for f in fili:
                f.join()
            r = {"i": i, "verso": verso, "latenza_ms": lat.get("wf")}
            if "pw" in caps:
                r["pw_ms"] = lat.get("pw")
            risultati.append(r)
            print(json.dumps(r), flush=True)
    finally:
        fcntl.ioctl(fd, UI_DEV_DESTROY)
        os.close(fd)
        durata = time.monotonic() - inizio
        print(json.dumps({"fps": {k: round(c.conta / durata, 1) for k, c in caps.items()},
                          "cpu%": {k: cpu(c.proc.pid, durata) for k, c in caps.items()},
                          "cpu%_python": round(sum(os.times()[:2]) / durata * 100, 1)}))
        for c in caps.values():
            c.chiudi()
    riassumi("wf", [r["latenza_ms"] for r in risultati])
    if a.pipewire:
        riassumi("pw", [r["pw_ms"] for r in risultati])
        riassumi("pw-wf", [r["pw_ms"] - r["latenza_ms"] for r in risultati
                           if r["pw_ms"] is not None and r["latenza_ms"] is not None])


def primo_cambio(cap, base, t0, soglia, esito, chiave):
    k = base[0]
    while True:
        fr = cap.prossimo(k, timeout=1.5)
        if fr is None:
            return
        k = fr[0]
        if fr[1] > t0 and diversi(base[2], fr[2], soglia):
            esito[chiave] = round((fr[1] - t0) * 1000, 1)
            return


def cpu(pid, durata):
    # tempo CPU del processo di cattura (utime+stime, figli esclusi) sulla durata della misura
    f = open(f"/proc/{pid}/stat").read().rsplit(")", 1)[1].split()
    return round((int(f[11]) + int(f[12])) / os.sysconf("SC_CLK_TCK") / durata * 100, 1)


def riassumi(nome, valori):
    v = sorted(x for x in valori if x is not None)
    if v:
        print(json.dumps({"misura": nome, "n": len(v), "persi": len(valori) - len(v), "p50": v[len(v) // 2],
                          "p95": v[min(len(v) - 1, round(len(v) * 0.95) - 1)], "min": v[0], "max": v[-1]}))


if __name__ == "__main__":
    main()
