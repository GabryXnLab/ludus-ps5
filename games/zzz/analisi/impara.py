# impara.py cartella : livello 1 della schivata imparata (DB.13), su conti già estratti (segnali-*, suoni-*, meta-* come li lascia conti.sh).
# Ogni battaglia è giudicata da un piano imparato dalle ALTRE. Da harness: uv run python ../games/zzz/analisi/impara.py <cartella>
import json,re,sys
from pathlib import Path
from dataclasses import replace
from ludus.verdict import Signals
from ludus import dodge_learn as L
GIOCO=L.Game.load(Path(__file__).resolve().parents[1]/'dodge.json')
d=Path(sys.argv[1]); GIOCO=replace(GIOCO,lead=tuple(map(int,sys.argv[2].split(',')))) if len(sys.argv)>2 else GIOCO   # prova di robustezza
NEMICI={'Tyrfing':['ombra-1','schivata-1798808603'],
 'Ambusher':['ombra-ambusher-1','vera-ambusher-s350','vera-ambusher-1','vera-ambusher-250b','vera-ambusher-doppia','vera-ambusher-catena','vera-ambusher-catena2','tocchi-1','passo-500'],
 'Hati':['ombra-hati-1','vera-hati-d400','vera-hati-catena'],'Rustler':['ombra-rustler-2','vera-rustler-1','vera-rustler-catena2']}
def load(n):
    s=json.load(open(d/f'segnali-{n}.json')); st=json.load(open(d/f'meta-{n}.json'))['start_ms']; f=d/f'suoni-{n}.txt'
    cue=[int(float(a))-st for a,_ in re.findall(r'([\d.]+) ms\s+punteggio ([\d.]+)',f.read_text())] if f.exists() else [c[0] for c in json.load(open(d/f'cue-{n}.json'))]
    cue+=[c[0] for c in s['cross'] if not any(abs(c[0]-q)<400 for q in cue) and not any(-150<c[0]-q<400 for q,_ in s['chimes'])]
    return L.steps(GIOCO,n,sorted(cue),Signals([tuple(c) for c in s['chimes']],s['perfect_labels'],s['assist_labels'],s['hits'],cue,[tuple(b) for b in s['blind']]),[p for p,b in s['press']+s.get('agent',[]) if b=='R1'])
S={e:[x for n in v for x in load(n)] for e,v in NEMICI.items()}
def riga(nome,r): print(f"  {nome:34} prese {r.won:3} perse {r.lost:3} ({'-' if r.rate is None else f'{r.rate:.0%}'}) | non si sa {r.unknown:2} | vuoto {r.empty:3} | sordi {r.deaf} | viste davvero {r.direct}")
tot={}
for e,data in S.items():
    altri=[x for k,v in S.items() if k!=e for x in v]; print(e,'battaglie',len(L.by_battle(data)),'passi',{k:sum(s.kind==k for s in data) for k in L.KINDS})
    R={'un tasto al segnale':L.evaluate({'cue':(110,)},data),'due regole vive (DB.8)':L.evaluate(GIOCO.general,data),'imparato dagli ALTRI nemici':L.evaluate(L.learn(altri),data)}
    for m in(1,2): R[f'imparato dal nemico, {m} tasti'],P=L.held_out(data,max_presses=m)
    for k,r in R.items(): riga(k,r); tot[k]=tot.get(k,L.Score())+r
    for k in L.KINDS: print('    solo',k,end=''); riga('',L.held_out([s for s in data if s.kind==k],max_presses=2)[0])
    print('    piani:',[(dict(p),n) for p,n in P.items()]); t=L.Trial(e); done=[]
    for n,b in L.by_battle(data).items(): t.shadow(L.learn(done,fallback=GIOCO.general),GIOCO.general,b); done+=b
    print('    promozione contro le due regole vive:',t.state,t.why)
print('STIMA CONTRO VERITÀ (quota prevista dalle altre battaglie → perfette vere)')
C=[c for x in S.values() for c in L.calibration(x)]
for a,b in((0,.34),(.34,.67),(.67,1.01)): q=[ok for p,ok in C if a<=p<b]; print(f'  prevista {a:.0%}-{min(b,1):.0%}: {sum(q)} su {len(q)}')
print('TUTTI'); [riga(k,r) for k,r in tot.items()]
# Tetti: il piano migliore scelto GUARDANDO le risposte (limite del livello 1) e il tasto migliore passo per passo (limite di chi sa quale attacco arriva).
import time
print('TETTI, non risultati'); A=B=L.Score()
for e,data in S.items():
    t0=time.process_time(); p=L.learn(data); dt=time.process_time()-t0; a=L.evaluate(p,data); b=L.Score()
    for s in data: b+=max((L.score(q,s) for q in [(),*((x,) for x in range(GIOCO.floor[s.kind],L.HORIZON,L.GRID))]),key=lambda r:(r.won-L.EMPTY_COST*r.empty,-r.lost))
    riga(e+': tempi fissi, a risposte viste',a); riga(e+': un tasto, attacco noto',b); A+=a; B+=b; print(f'    imparare: {dt:.1f} s di un core, {len(data)} passi')
riga('tutti: tempi fissi',A); riga('tutti: attacco noto',B)
