# politica.py conti ritagli : livelli 2 (vicini) e 3 (alberi su ritaglio, quadro e tempo) come TASTI, contro le due regole vive, su tutti i colpi (DB.14).
# Esempi e soglia solo dalle altre battaglie: la soglia si sceglie su predizioni fatte a loro volta tenendo fuori la battaglia (3 gruppi). --with numpy --with scikit-learn
from pathlib import Path
exec(Path(__file__).with_name('separa.py').read_text().split('def prova(')[0])
from multiprocessing import get_context
NEM={'Ambusher':'ombra-ambusher-1 vera-ambusher-s350 vera-ambusher-1 vera-ambusher-250b vera-ambusher-doppia vera-ambusher-catena vera-ambusher-catena2 tocchi-1 passo-500 misto-ambusher-1','Hati':'ombra-hati-1 vera-hati-d400 vera-hati-catena','Rustler':'ombra-rustler-2 vera-rustler-1 vera-rustler-catena2'}
D={e:[prep(n) for n in v.split()] for e,v in NEM.items()}
def fit(tr,m):
    Y=np.concatenate([a['y'] for a in tr]); T=np.concatenate([a['tt'] for a in tr]); ps=[PCA(30,random_state=0,svd_solver='randomized').fit(np.concatenate([a['f'][i][::4] for a in tr])) for i in(0,1)]
    z=lambda a:np.c_[ps[0].transform(a['f'][0]),ps[1].transform(a['f'][1]),a['tt']]; X=np.concatenate([z(a) for a in tr])
    if m=='vicini': X=X[:,:30]; c=KN(25).fit(X,Y); return lambda a:c.predict_proba(z(a)[:,:30])[:,1]
    c=GB(max_iter=50,max_bins=63,early_stopping=False,l2_regularization=5).fit(X,Y); return lambda a:c.predict_proba(z(a))[:,1]
IMP='tempi imparati, immagine dove tacciono'; PRIMA={IMP:None,'da solo':{},'dopo la regola al segnale':{L.CUE:GIOCO.general[L.CUE]},'solo dove non c è segnale':{k:GIOCO.general[k] for k in L.KINDS}}
def una(q):
    import time; t0=time.process_time(); w0=time.time()
    F=Path(sys.argv[1]).parent/('politica-'+os.environ['COLPI'] if 'COLPI' in os.environ else 'politica')/('-'.join(map(str,q))+'.json')   # già fatta: si riprende
    if F.exists(): z=json.loads(F.read_text()); return z[0],z[1],z[2],{k:(h,L.Score(*v)) for k,(h,v) in z[3].items()}
    e,i,m=q; S=D[e]; a=S[i]; tr=[b for b in S if b is not a]; g=min(3,len(tr)); inn=[]
    for k in range(g): f=fit([b for j,b in enumerate(tr) if j%g!=k],m); inn+=[(b,f(b)) for j,b in enumerate(tr) if j%g==k]
    p=fit(tr,m)(a); o={}
    for nome,first in PRIMA.items():
        if first is None: first=L.learn([x for b in tr for x in b['b']])
        th=Q.best_threshold(lambda h:sum((Q.judge_pose(b['t'],pb,h,b['b'],first) for b,pb in inn),L.Score())); o[nome]=(th,Q.judge_pose(a['t'],p,th,a['b'],first))
    F.parent.mkdir(exist_ok=True); F.write_text(json.dumps([e,m,a['n'],{k:(h,list(vars(v).values())) for k,(h,v) in o.items()}])); print(q,f'{time.process_time()-t0:.0f} s di CPU, {time.time()-w0:.0f} veri',flush=True)
    return e,m,a['n'],o
if __name__=='__main__':
    with get_context('fork').Pool(4) as P: O=P.map(una,[(e,i,m) for m in('vicini','alberi') for e in D for i in range(len(D[e]))],1)
    tot={}
    for e in [*D,'TUTTI']:
        al=[s for k in D if e in(k,'TUTTI') for a in D[k] for s in a['b']]; print(e); riga('un tasto al segnale',L.evaluate({'cue':(110,)},al)); riga('due regole vive',L.evaluate(GIOCO.general,al))
        riga('tempi imparati, livello 1',sum((L.held_out([s for a in D[k] for s in a['b']])[0] for k in D if e in(k,'TUTTI')),L.Score()))
        for m in('vicini','alberi'):
            for nome in PRIMA: x=[o[nome] for k,mm,_,o in O if mm==m and e in(k,'TUTTI')]; riga(f'{m} {nome}',sum((r for _,r in x),L.Score())); print('      soglie',[h for h,_ in x]) if e!='TUTTI' else 0
    b=load('schivata-1798810477')['b']; print('BATTAGLIA VERA, tasti del proprietario'); riga('un tasto al segnale',L.evaluate({'cue':(110,)},b)); riga('due regole vive',L.evaluate(GIOCO.general,b)); print('   R1 suoi: perfette',sum(bool(s.good) for s in b),'colpi subiti',sum(len(s.hits) for s in b))
