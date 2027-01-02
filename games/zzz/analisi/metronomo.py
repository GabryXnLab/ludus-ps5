# metronomo.py conti ritagli : controllo del livello 2 (DB.14). Dove non c'è segnale si preme a intervalli fissi, senza guardare niente: la posa vale solo se fa meglio a parità di scatti a vuoto.
# Legge le prove già fatte da politica.py. uv run --with numpy python …
import sys; from pathlib import Path
exec(Path(__file__).with_name('posa2.py').read_text().split('tot={}')[0])
from math import comb
P=d.parent/'politica'; REG={k:L.CHAIN[k] for k in L.KINDS}; NOME='solo dove non c è segnale'; PASSI=[*range(400,2001,100),2500,3000,4000,6000,10**9]
def ritmo(b,x): return sum((L.score(REG[s.kind] if s.kind in REG else [int(q-s.at) for q in np.arange((s.at//x+1)*x,s.end,x)],s) for s in b),L.Score())
T={}
for e,v in NEMICI.items():
    S=[load(n) for n in v.split()]; print(e); V={x:[ritmo(a['b'],x) for a in S] for x in PASSI}
    base=[L.evaluate(L.CHAIN,a['b']) for a in S]; riga('due regole vive',sum(base,L.Score()))
    M=[]
    for i in range(len(S)): x=max(PASSI,key=lambda x:sum(r.won-L.EMPTY_COST*r.empty for j,r in enumerate(V[x]) if j!=i)); M.append(V[x][i])
    riga('regole vive + metronomo scelto fuori',sum(M,L.Score()))
    for x in PASSI[:-1]: riga(f'   ogni {x} ms',sum(V[x],L.Score()))
    for m in('vicini','alberi'):
        Z=[L.Score(*json.loads((P/f'{e}-{i}-{m}.json').read_text())[3][NOME][1]) for i in range(len(S))]; riga(f'regole vive + {m}',sum(Z,L.Score()))
        for n,B in(('regole vive',base),('metronomo',M)):
            g=[r.won-b.won for r,b in zip(Z,B)]; w,l=sum(x>0 for x in g),sum(x<0 for x in g); p=sum(comb(w+l,k) for k in range(w,w+l+1))/2**(w+l); print(f'      contro {n}: battaglie migliori {w}, peggiori {l}, p={p:.3f}; prese in più {g}')
            for c in(.1,.2,.3,.5): print(f'        peso a vuoto {c}: {sum(r.won-c*r.empty for r in Z):.0f} contro {sum(b.won-c*b.empty for b in B):.0f}',end='')
            print()
