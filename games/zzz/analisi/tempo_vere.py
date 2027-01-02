# tempo_vere.py cartella altri-conti : battaglie vere (DB.15), un solo tasto dopo il segnale d'attacco. Un segnale per volta tenuto da parte, e metà contro metà, contro le regole vive.
import numpy as np
from ritroso import GIOCO,load
from ludus import dodge_learn as L
S=[load(n) for n in('battaglia-1','schivata-1798810477')]; X=sorted((s for a in S for s in a['b'] if s.kind=='cue'),key=lambda s:(s.battle,s.at)); N=len(X); G=list(range(110,901,20))
r=lambda p,s:L.score(p,s); dire=lambda k,v:print(f'{k:46} prese {v.won} perse {v.lost} non si sa {v.unknown} a vuoto {v.empty} veri {v.direct}'); somma=lambda z:sum(z,L.Score())
T={p:[r((p,),s) for s in X] for p in G}; val=lambda p,I:sum(T[p][i].won-L.EMPTY_COST*T[p][i].empty for i in I)
solido=lambda p,I:val(p,I)+sum(val(p+d,I) for d in(-40,-20,0,20,40) if p+d in T)/5
scegli=lambda I:max(G,key=lambda p:(solido(p,I),-p))
print(N,'passi dal segnale'); V=[r(GIOCO.general['cue'],s) for s in X]; dire('regole vive 110+460',somma(V)); dire('un tasto a 110',somma(T[110]))
for p in range(190,500,40): dire(f'un tasto a {p} (tutti i dati)',somma(r((p,),s) for s in X))
Q=[scegli([j for j in range(N) if j!=i]) for i in range(N)]; O=[T[q][i] for i,q in enumerate(Q)]; dire(f'tempo imparato, un segnale da parte {sorted(set(Q))}',somma(O))
def coppie(A,B):
    k=[(a.won,b.won) for a,b in zip(A,B) if not a.unknown and not b.unknown and (a.won+a.lost or b.won+b.lost)]; m=sum(a>b for a,b in k); w=sum(a<b for a,b in k); return f'a coppie su {len(k)}: {m} a {w}, p {L.sign_p(m,w):.3f}'
print(coppie(O,V)); mezzi=[i for i in range(N) if i<N//2],[i for i in range(N) if i>=N//2]; O2=[None]*N
for A,B in(mezzi,mezzi[::-1]):
    q=scegli(A)
    for i in B: O2[i]=T[q][i]
    dire(f'imparato su una metà ({q}), provato sull\'altra',somma(O2[i] for i in B)); dire('   regole vive, stessa metà',somma(V[i] for i in B))
print(coppie(O2,V))
for s,v,o in zip(X,V,O): print(s.battle[:9],s.at,'colpi',s.hits,'tasti',s.presses,'| vive',v.won,v.lost,v.unknown,'| imparato',o.won,o.lost,o.unknown)
