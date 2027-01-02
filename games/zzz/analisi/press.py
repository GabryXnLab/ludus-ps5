import json,sys
D='schivata-1798810477'; L=lambda p:[json.loads(l) for l in open(D+p).read().split('\n')[:-1]]
st=json.load(open(D+'/meta.json'))['start_ms']; O=L('/owner.jsonl'); p=0; N={1:'X',2:'O',4:'Q',8:'T',16:'L1',32:'R1',64:'L3',128:'R3',4096:'OPT'}
ev=[]
for o in O:
    b=o['buttons']
    for k,n in N.items():
        if b&k and not p&k: ev.append((o['t_ms']-st,n))
    p=b
from collections import Counter
print(Counter(n for _,n in ev),ev[-1]); print([e for e in ev if e[1] in('X','L1','R1','OPT','O')])
