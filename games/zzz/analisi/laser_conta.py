# laser_conta.py cartella soglia tilt_min tilt_max immagini [v] : episodi e falsi dai file di laser_tutte.py (angoli-*.npz), con la stessa regola di `red_cross` nel motore:
# almeno due rette accese per la soglia, a 12 gradi o più, entrambe a tilt_min..tilt_max gradi dall'asse più vicino, per N immagini di fila. Fine episodio dopo 1000 ms (il cooldown).
import sys,glob,numpy as np
C,q,a,b,n=sys.argv[1],float(sys.argv[2]),*map(int,sys.argv[3:6]); G=np.arange(180); G=np.minimum(G%90,90-G%90); ok=(G>=a)&(G<=b); tot=dur=0
def coppia(v):
    i=np.nonzero(ok&(v>=q*255))[0]
    return any(((i-k)%180>=12)[((k-i)%180)>=12].any() for k in i) if len(i)>1 else False
for f in sorted(glob.glob(C+'/angoli-*.npz')):
    z=np.load(f); t,V,B=z['t'],z['V'],z['B']; on=np.array([coppia(v) for v in V],bool); e=[]; run=0; last=-10**9
    for k in range(len(t)):
        run=run+1 if on[k] else 0
        if run==n and t[k]-last>=1000: last=t[k]; j=V[k]*ok; i=j.argmax(); e.append((int(t[k]),int(i),int(np.where(np.minimum((G*0+np.arange(180)-i)%180,(i-np.arange(180))%180)>=12,j,0).argmax())))
    m=np.diff(t,append=t[-1:]).clip(0,200)[B].sum()/60000; tot+=len(e); dur+=m; print(f'{f.split("angoli-")[1][:-4]:28} {m:5.2f} min  {len(e):3}',e if 'v' in sys.argv else '')
print(f'TOTALE {tot} in {dur:.1f} min = {tot/dur:.2f} al minuto')
