# separa.py conti ritagli : quanto l'immagine dice «premi adesso» (DB.14). AUC (0,5 = caso, 1 = perfetto) su battaglie mai viste, per modelli piccoli.
# Solo le immagini FUORI dalla portata del primo segnale: lì le regole vive sono deboli. uv run --with numpy --with scikit-learn python …
import sys,warnings,numpy as np
warnings.filterwarnings('ignore'); sys.argv=[sys.argv[0],*sys.argv[1:3],'nessuno']
from pathlib import Path
exec(Path(__file__).with_name('posa2.py').read_text().split('NEMICI=')[0])
from sklearn.decomposition import PCA
from sklearn.ensemble import HistGradientBoostingClassifier as GB
from sklearn.linear_model import LogisticRegression as LR
from sklearn.neighbors import KNeighborsClassifier as KN
from sklearn.metrics import roc_auc_score as auc
def prep(n):
    a=load(n); z=np.load(R/f'ritagli-{n}.npz'); i=np.arange(len(a['t'])); k,tau=a['a']
    o=[]
    for q in('crop','full'):
        c=half(z[q]).reshape(len(i),-1)/255; o.append(np.concatenate([c,c-c[np.maximum(i-2,0)],c[np.maximum(i-2,0)]-c[np.maximum(i-5,0)]],1).astype(np.float32))
    a['f']=o; a['tt']=np.stack([k==0,k==1,k==2,k<0,np.where(k<0,0,tau/1000)],1).astype(np.float32); a['far']=k!=0; return a
def prova(tr,te,nome):
    far=np.concatenate([a['far'] for a in te]); Y=np.concatenate([a['y'] for a in tr]); y=np.concatenate([a['y'] for a in te])[far]; r={}
    T=np.concatenate([a['tt'] for a in tr]); t=np.concatenate([a['tt'] for a in te])[far]
    if y.sum()<5 or (~y).sum()<5 or Y.sum()<20: return print(nome,'troppo poche immagini buone',int(y.sum()))
    r['solo tempo']=auc(y,GB(max_iter=60).fit(T,Y).predict_proba(t)[:,1])
    for i,q in enumerate(('ritaglio','quadro')):
        X=np.concatenate([a['f'][i] for a in tr]); x=np.concatenate([a['f'][i] for a in te])[far]; p=PCA(40,random_state=0,svd_solver='randomized').fit(X); X,x=p.transform(X),p.transform(x)
        r[q+' vicini']=auc(y,KN(25).fit(X,Y).predict_proba(x)[:,1]); r[q+' lineare']=auc(y,LR(C=.1,max_iter=300,class_weight='balanced').fit(X,Y).predict_proba(x)[:,1]); r[q+' alberi+tempo']=auc(y,GB(max_iter=80,l2_regularization=5).fit(np.c_[X,T],Y).predict_proba(np.c_[x,t])[:,1])
    return r
def media(nome,L_): L_=[r for r in L_ if r]; print(nome,len(L_),'prove'); [print(f'   {k:24} AUC {np.mean([r[k] for r in L_]):.2f}  (da {min(r[k] for r in L_):.2f} a {max(r[k] for r in L_):.2f})') for k in L_[0]] if L_ else 0
A=[prep(n) for n in 'ombra-ambusher-1 vera-ambusher-s350 vera-ambusher-1 vera-ambusher-250b vera-ambusher-doppia vera-ambusher-catena vera-ambusher-catena2 tocchi-1 passo-500 misto-ambusher-1'.split()]
from multiprocessing import get_context
B=prep('schivata-1798810477'); t=B['t']; keep=np.zeros(len(t),bool)
for s in B['b']: keep|=(t>=s.at)&(t<s.end)
def cut(m): m=m&keep; return {**B,'f':[q[m] for q in B['f']],'tt':B['tt'][m],'y':B['y'][m],'far':B['far'][m]}
e=np.quantile(t[B['y']],.5); print('boss: colpi e perfette',sum(len(s.hits)+bool(s.good) for s in B['b']),'| immagini buone',int(B['y'].sum()))
G=([([b for b in A if b is not a],[a]) for a in A],[([cut(t<e)],[cut(t>=e)]),([cut(t>=e)],[cut(t<e)])],[(A,[cut(t>0)])])
def una(k): r=prova(*G[k[0]][k[1]],str(k)); print(k,{a:round(float(b),2) for a,b in (r or {}).items()},flush=True); return k[0],r
if __name__=='__main__':
    with get_context('fork').Pool(4) as P: O=P.map(una,[(g,i) for g in(1,2,0) for i in range(len(G[g]))],1)
    for g,nome in enumerate(('Ambusher, una battaglia fuori','Battaglia vera, metà contro metà','Ambusher → battaglia vera')): media(nome,[r for k,r in O if k==g])
