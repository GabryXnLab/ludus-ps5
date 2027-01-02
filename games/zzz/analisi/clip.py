# clip.py sessione da_ms a_ms : un pezzo di registrazione compressa come sessione a sé (solo immagini, audio muto), in tar sullo standard output, per `ludus reflex test` altrove.
import sys,json,io,tarfile,struct,subprocess
D,lo,hi=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]); m=json.load(open(D+'/meta.json')); W,H,st=m['width'],m['height'],m['start_ms']
fr=[json.loads(l) for l in open(D+'/frames.jsonl') if l.strip().endswith('}')]; fr=[f for f in fr if 'file' in f]; ix=[k for k,f in enumerate(fr) if lo<=f['t_ms']-st<=hi]; n=W*H*3
p=subprocess.run(['ffmpeg','-v','error','-threads','1','-ss',str(max(0,ix[0]/20-.01)),'-i',D+'/frames.mkv','-frames:v',str(len(ix)),'-f','rawvideo','-pix_fmt','rgb24','-'],stdout=subprocess.PIPE).stdout; assert len(p)==n*len(ix)
m.pop('declares_end',None); m['version']=1; o=tarfile.open(fileobj=sys.stdout.buffer,mode='w|'); nome=f'{D}-{lo}'
def add(f,b): i=tarfile.TarInfo(f'{nome}/{f}'); i.size=len(b); o.addfile(i,io.BytesIO(b))
t0=fr[ix[0]]['t_ms']; q=(fr[ix[-1]]['t_ms']-t0)//10+1; z=q*1920   # audio muto: `reflex test` lo pretende
add('meta.json',json.dumps(m).encode()); add('inputs.jsonl',b''); add('audio.jsonl',''.join(json.dumps(dict(t_ms=t0+10*i,offset=960*i,len=960))+'\n' for i in range(q)).encode())
add('audio.wav',b'RIFF'+struct.pack('<I',36+z)+b'WAVEfmt '+struct.pack('<IHHIIHH',16,1,2,48000,192000,4,16)+b'data'+struct.pack('<I',z)+bytes(z))
add('frames.jsonl',''.join(json.dumps(fr[k])+'\n' for k in ix).encode())
for j,k in enumerate(ix): add(fr[k]['file'],p[j*n:(j+1)*n])
o.close()
