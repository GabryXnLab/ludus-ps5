# ombra1.py cartella altri-conti : la prova in ombra (Trial) sulle registrazioni in ordine di tempo, e la stima contro i tasti veri, coi colpi dal numero (DB.15)
import sys; from pathlib import Path
s=Path(__file__).with_name('ritroso.py').read_text().split('def tasti(')[0].replace("ch={'suono':suono(n,st)}","ch={}").replace("    if (C/'ritagli'","    if 0 and (C/'ritagli'"); exec(s)
cal=[]
for e in('Ambusher','Hati','Rustler'):
    N=sorted(NEMICI[e].split(),key=lambda n:json.loads(conti(f'meta-{n}.json').read_text())['start_ms']); t=L.Trial(e); visti=[]; print(e)
    for n in N:
        D=load(n)['b']; K=[x for x in D if x.kind in L.KINDS]; prima=t.state; t.shadow(L.learn(visti,fallback=GIOCO.general),GIOCO.general,K); visti+=D
        print(f'   {n:24} {t.state:8} attacchi {t.attacks:3} meglio {t.better:2} peggio {t.worse:2} vuoto {t.empty:3} | {t.why}')
    cal+=L.calibration(visti)
for lo,hi in((0,.34),(.34,.67),(.67,1.01)): z=[ok for p,ok in cal if lo<=p<hi]; print(f'previsti {lo:.0%}-{min(hi,1):.0%}: {sum(z)} perfetti su {len(z)} tasti veri')
