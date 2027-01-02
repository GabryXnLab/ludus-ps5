# rifai1.py cartella altri-conti : livello 1 (tempi imparati) rimisurato coi colpi letti dal numero del danno (DB.15), con le prove che possono smentirlo. --with numpy --with scipy
import sys; from pathlib import Path
s=Path(__file__).with_name('ritroso.py').read_text().split('def tasti(')[0]
s=s.replace("ch={'suono':suono(n,st)}","ch={}").replace("    if (C/'ritagli'","    if 0 and (C/'ritagli'")   # qui suono e immagini non servono
exec(s)
def riga(nome,r): print(f"  {nome:40} prese {r.won:3} perse {r.lost:3} ({'-' if r.rate is None else f'{r.rate:.0%}'}) | non si sa {r.unknown:2} | vuoto {r.empty:3} | veri {r.direct}",flush=True)
def confronta(D,**k):   # D: passi; ogni battaglia fuori. Attacchi a coppie, solo dove di entrambi si sa l'esito
    A=B=L.Score(); g=p=0; CO=[0]*7; bg=bp=0
    for n,mine in L.by_battle(D).items():
        pl=L.learn([x for x in D if x.battle!=n],**k); a=[L.score(pl.get(x.kind,()),x) for x in mine]; b=[L.score(GIOCO.general.get(x.kind,()),x) for x in mine]; A+=sum(a,L.Score()); B+=sum(b,L.Score())
        ok=[(x,y) for x,y in zip(a,b) if not x.unknown and not y.unknown]; g+=sum(x.won>y.won for x,y in ok); p+=sum(x.won<y.won for x,y in ok); CO=[i+j for i,j in zip(CO,(len([1 for x,y in ok if x.won+x.lost and y.won+y.lost]),sum(x.won for x,y in ok if x.won+x.lost and y.won+y.lost),sum(y.won for x,y in ok if x.won+x.lost and y.won+y.lost),sum(x.won+x.lost+x.unknown for x in a),sum(y.won+y.lost+y.unknown for y in b),sum(x.won+x.lost for x,y in ok if x.won+x.lost and y.won+y.lost),sum(y.won+y.lost for x,y in ok if x.won+x.lost and y.won+y.lost)))]; u,v=sum(x.won for x,_ in ok),sum(y.won for _,y in ok); bg+=u>v; bp+=u<v
    confronta.co=CO; return A,B,(g,p,round(L.sign_p(g,p),4)),(bg,bp)
T={}
for come in(['numero'] if len(sys.argv)>3 else ['numero','vita','numero, tutti i colpi']):
    print('COLPI DA:',come); tutti=[]
    for e in('Ambusher','Hati','Rustler'):
        S=[load(n,come=='vita') for n in NEMICI[e].split() if (C/'num'/f'numero-{n}.jsonl').exists()]
        if come=='numero, tutti i colpi':
            s2=s.replace("b=[replace(x,hits","_=[replace(x,hits"); exec(s2); S=[load(n) for n in NEMICI[e].split()]; exec(s)
        D=[x for a in S for x in a['b']]; T[come,e]=D
        for m in(1,2):
            A,B,t,b=confronta(D,max_presses=m)
            if m==1: riga(f'{e}: regole vive',B)
            riga(f'{e}: tempi imparati, {m} tasti',A); print(f'      a coppie: meglio {t[0]}, peggio {t[1]}, p={t[2]}; battaglie {b[0]} a {b[1]}; passi con esito noto per tutti e due {confronta.co[0]}: imparati {confronta.co[1]}, vive {confronta.co[2]}; attacchi in quei passi {confronta.co[5]} e {confronta.co[6]}; attacchi in tutto, ignoti compresi, {confronta.co[3]} e {confronta.co[4]}')
if len(sys.argv)>3: raise SystemExit
print('ANTICIPO AMMESSO (colpi dal numero, 2 tasti)')
for lead in((130,420),(160,380),(180,350),(200,330)):
    for e in('Ambusher','Hati','Rustler'): A,B,t,b=confronta([replace(x,game=replace(GIOCO,lead=lead)) for x in T['numero',e]]); print(' ',lead,f'{e:9} imparati {A.won}/{A.won+A.lost} vuoto {A.empty} | vive {B.won}/{B.won+B.lost} vuoto {B.empty} | a coppie {t}')
print('PIANI su tutte le battaglie',{e:L.learn(T['numero',e]) for e in('Ambusher','Hati','Rustler')})
print('BATTAGLIE VERE, piano di Ambusher')
for n in NEMICI['Battaglie vere'].split():
    D=load(n)['b']; riga(n+': regole vive',L.evaluate(GIOCO.general,D)); riga(n+': piano di Ambusher',L.evaluate(L.learn(T['numero','Ambusher']),D))
