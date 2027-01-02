# hud.py sessione… : per la condizione «solo in battaglia». Quote di colore nelle targhette dei tasti e nell'HUD, per immagine → ../zzz-analisi/hud-<sessione>.npz
# Nomi e riquadri in coordinate 1280×720, come nelle regole
import json,sys,os,numpy as np
from posa import frames
C={'targaR1':((15,15,15),25,(1030,681,26,17)),'targaL1':((15,15,15),25,(1173,681,26,17)),'targaQ':((15,15,15),25,(958,681,24,17)),'biancoR1':((240,240,240),40,(1030,681,26,17)),
   'biancoL1':((240,240,240),40,(1173,681,26,17)),'pausa':((15,15,15),25,(50,35,35,32)),'anelloR1':((20,20,20),30,(1016,618,54,54)),'vita':((15,15,15),30,(170,30,450,40))}
def share(a,rgb,tol,roi,k):
    x,y,w,h=[int(v*k) for v in roi]; p=a[y:max(y+h,y+1),x:max(x+w,x+1)].astype(np.int16); return float((np.abs(p-np.array(rgb))<=tol).all(-1).mean())
if __name__=='__main__':
    for D in sys.argv[1:]:
        m=json.load(open(D+'/meta.json')); W,H,st=m['width'],m['height'],m['start_ms']; fr=[json.loads(l) for l in open(D+'/frames.jsonl') if l.strip().endswith('}')]; fr=[f for f in fr if 'file' in f]; k=W/1280
        V=np.array([[share(a,*c,k) for c in C.values()] for a in frames(D,W,H,fr)]); t=np.array([f['t_ms']-st for f in fr]); np.savez('../zzz-analisi/hud-'+D+'.npz',t=t,V=V,n=list(C))
        print(D,len(t)); [print('  %-9s'%n,np.round(np.percentile(V[:,i],[0,1,5,25,50,75,95,99,100]),2)) for i,n in enumerate(C)]
