# ritroso.py cartella(~/.cache/ludus-impara) altri-conti [nemico…] : voce I-D (DB.15). Dal colpo (numero del danno) a ritroso: segnali nel suono e nel ritaglio, gruppi, e tasti provati
# su battaglie tenute da parte, contro le due regole vive. Una riga di esito per battaglia in cartella/ritroso/. uv run --with numpy --with scipy python …
import json,re,sys,wave,subprocess,numpy as np
from pathlib import Path
from dataclasses import replace
from multiprocessing import get_context
from ludus.verdict import Signals
from ludus import dodge_learn as L, precursor as Pr
GIOCO=L.Game.load(Path(__file__).resolve().parents[1]/'dodge.json')
from ludus.damage_number import Spot,hits as numeri
C,ALT=Path(sys.argv[1]),Path(sys.argv[2])
NEMICI={'Ambusher':'ombra-ambusher-1 vera-ambusher-s350 vera-ambusher-1 vera-ambusher-250b vera-ambusher-doppia vera-ambusher-catena vera-ambusher-catena2 tocchi-1 passo-500 misto-ambusher-1 prova17-ambusher-3 due-controller-1','Hati':'ombra-hati-1 vera-hati-d400 vera-hati-catena','Rustler':'ombra-rustler-2 vera-rustler-1 vera-rustler-catena2','Battaglie vere':'schivata-1798810477 battaglia-1'}
def conti(nome): return next(f for d in(C/'conti',ALT) if (f:=d/nome).exists())
def suono(n,st):
    x=np.frombuffer(subprocess.run(['ffmpeg','-v','error','-i',C/'audio'/f'{n}.flac','-f','s16le','-'],capture_output=True,check=True).stdout,np.int16).astype(np.float32)/32768
    H,N=320,512; F=np.abs(np.fft.rfft(np.lib.stride_tricks.sliding_window_view(x,N)[::H]*np.hanning(N),axis=1))**2; f=np.fft.rfftfreq(N,1/16000)
    mel=lambda v:2595*np.log10(1+v/700); e=np.interp(np.linspace(mel(150),mel(7600),26),mel(np.linspace(0,8000,2000)),np.linspace(0,8000,2000)); W=np.maximum(0,np.minimum((f-e[:-2,None])/(e[1:-1]-e[:-2])[:,None],(e[2:,None]-f)/(e[2:]-e[1:-1])[:,None]))
    M=np.log10(F@W.T+1e-5); M-=M.mean(0); K=10; X=np.lib.stride_tricks.sliding_window_view(M,K,axis=0).reshape(-1,24*K).astype(np.float32); X-=X.mean(1,keepdims=True); X/=np.linalg.norm(X,axis=1,keepdims=True)+1e-3
    au=[json.loads(l) for l in open(C/'tempi'/n/'audio.jsonl') if l.strip().endswith('}')]; au=[a for a in au if 'offset' in a]; o=np.array([a['offset'] for a in au])//6; tt=np.array([a['t_ms']-st for a in au])
    fine=np.arange(len(X))*H+(K-1)*H+N; q=np.clip(np.searchsorted(o,fine,'right')-1,0,len(o)-1); return (tt[q]+(fine-o[q])/16).astype(int),X
def ritagli(n):
    from ludus.dodge_pose import features
    z=np.load(C/'ritagli'/f'ritagli-{n}.npz'); c=z['crop']; h,w=c.shape[1]//2,c.shape[2]//2; return z['t'],features(c[:,:h*2,:w*2].reshape(len(c),h,2,w,2).mean((2,4)))
def load(n,da_vita=False):
    s=json.loads(conti(f'segnali-{n}.json').read_text()); st=json.loads(conti(f'meta-{n}.json').read_text())['start_ms']; R=[(t,[Spot(*q) for q in r]) for t,r in map(json.loads,open(C/'num'/f'numero-{n}.jsonl'))]
    h=s['hits'] if da_vita else numeri(R); end=R[-1][0]
    cue=[int(float(a))-st for a,_ in re.findall(r'([\d.]+) ms\s+punteggio ([\d.]+)',conti(f'suoni-{n}.txt').read_text())]; cue+=[c[0] for c in s['cross'] if not any(abs(c[0]-q)<400 for q in cue) and not any(-150<c[0]-q<400 for q,_ in s['chimes'])]
    b=L.steps(GIOCO,n,sorted(cue),Signals([tuple(c) for c in s['chimes']],s['perfect_labels'],s['assist_labels'],h,cue,[tuple(x) for x in s['blind']]),[p for p,k in s['press']+s.get('agent',[]) if k=='R1'],end)
    ev=[x for i,x in enumerate(h) if not i or x-h[i-1]>=GIOCO.deaf_after_hit+GIOCO.lead[0]]   # i colpi a ridosso di un altro non si possono schivare: conta il primo
    E=set(ev); b=[replace(x,hits=tuple(q for q in x.hits if x.at+q in E)) for x in b]
    strikes=np.array(sorted([*ev,*(x.at+sum(x.good)//2+GIOCO.aim for x in b if x.good)]),int); ch={'suono':suono(n,st)}
    if (C/'ritagli'/f'ritagli-{n}.npz').exists(): ch['ritaglio']=ritagli(n)
    return dict(n=n,b=b,hits=h,ev=ev,end=end,tr={k:Pr.Track(n,t,x,strikes,tuple(map(tuple,s['blind']))) for k,(t,x) in ch.items()})
def tasti(S,x):    # dai tasti della battaglia intera a quelli di un passo
    return lambda s:[p-s.at for p in x if s.at<=p<s.end]
def conta(b,f): return sum((L.score(sorted(f(s)),s) for s in b),L.Score())
def riga(nome,r): print(f"  {nome:44} prese {r.won:3} perse {r.lost:3} ({'-' if r.rate is None else f'{r.rate:.0%}'}) | non si sa {r.unknown:2} | vuoto {r.empty:3} | sordi {r.deaf} | veri {r.direct}",flush=True)
def dirada(x):
    o=[]
    for p in sorted(x):
        if not o or p-o[-1]>=GIOCO.min_gap: o.append(p)
    return o
def nemico(e):
    S=[load(n) for n in NEMICI[e].split() if (C/'num'/f'numero-{n}.jsonl').exists() and (C/'audio'/f'{n}.flac').exists()]; out=[e,len(S),sum(a['end'] for a in S)/6e4,sum(len(a['hits']) for a in S),sum(len(a['ev']) for a in S)]; R={'regole vive':sum((conta(a['b'],lambda s:GIOCO.general.get(s.kind,())) for a in S),L.Score())}; R['tempi imparati, livello 1']=L.held_out([x for a in S for x in a['b']])[0]; G={}; segno={}
    canali=[k for k in('suono','ritaglio') if all(k in a['tr'] for a in S)]; P={k:[] for k in canali}
    for k in canali:
        M=Pr.Miner([a['tr'][k] for a in S],GIOCO,80); print(e,k,len(M.cands),'candidati',flush=True); G[k]=[(g.lag,round(g.threshold,2),g.covers,g.false,g.battles) for g in M.mine()]
        for i,a in enumerate(S): P[k].append([p for g in M.mine(without=i) for p in g.presses(a['tr'][k].t,a['tr'][k].x)])
    if len(canali)>1: P['tutti e due']=[sum((P[k][i] for k in canali),[]) for i in range(len(S))]
    for k,T in P.items():
        for nome,f in((f'solo segnali trovati ({k})',lambda s,x:tasti(None,x)(s)),(f'regole vive, segnali dove tacciono ({k})',lambda s,x:GIOCO.general[s.kind] if s.kind in GIOCO.general else tasti(None,x)(s))):
            r=[conta(a['b'],lambda s:f(s,dirada(T[i]))) for i,a in enumerate(S)]; R[nome]=sum(r,L.Score()); v=[conta(a['b'],lambda s:GIOCO.general.get(s.kind,())) for a in S]; segno[nome]=(sum(x.won>y.won for x,y in zip(r,v)),sum(x.won<y.won for x,y in zip(r,v)))
    return out,R,G,segno
if __name__=='__main__':
    E=sys.argv[3:] or list(NEMICI)
    for e in E:
        o,R,G,segno=nemico(e); print(f'{o[0]}: {o[1]} battaglie, {o[2]:.1f} min, {o[3]} colpi dal numero, {o[4]} schivabili'); [riga(k,r) for k,r in R.items()]
        for k,g in G.items(): print(f'   gruppi dal {k} (anticipo ms, soglia, colpi e perfette spiegati, a vuoto, battaglie):',g)
        print('   battaglie migliori e peggiori delle regole vive:',segno,flush=True)
