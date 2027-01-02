# foglio_mkv.py sessione passo_ms ms:da:a … : come foglio.sh ma da frames.mkv (le registrazioni compresse); scrive /tmp/vedi/foglio_mkv.jpg
import sys,json,subprocess,tempfile,os
D,step=sys.argv[1],int(sys.argv[2]); st=json.load(open(D+'/meta.json'))['start_ms']; t=[f['t_ms']-st for f in (json.loads(l) for l in open(D+'/frames.jsonl') if l.strip().endswith('}')) if 'file' in f]
O=tempfile.mkdtemp(); c=0
for r,a in enumerate(sys.argv[3:]):
    m,d,z=map(int,a.split(':')); N=range(d,z+1,step); c=max(c,len(N))
    for j,x in enumerate(N):
        k=min(range(len(t)),key=lambda i:abs(t[i]-m-x)); subprocess.run(['ffmpeg','-v','error','-ss',str(max(0,k/20-.01)),'-i',D+'/frames.mkv','-frames:v','1','-vf','scale=%s:-1'%os.environ.get('G','360'),f'{O}/{r:02}-{j:02}.png'],check=True)
subprocess.run(f'magick montage {O}/*.png -tile {c}x -geometry +2+2 -quality 80 /tmp/vedi/foglio_mkv.jpg; rm -r {O}',shell=True,check=True)
