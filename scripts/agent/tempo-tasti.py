"""tempo-tasti.py <tasto> <n> <durata_ms> <pausa_ms>: sul PC dello stream, preme n volte e fotografa di continuo in
/dev/shm/ludus-tempo (log.json: istanti di tasti e foto). Solo tasti di spostamento. Con quei file si misura tasto → cursore → pannello."""
import json,os,socket,subprocess,sys,threading,time
key,n,dur,gap=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]),int(sys.argv[4])
S=f"/run/user/{os.getuid()}/ludus.sock"
S=os.environ.get("SOCK",S)
def call(c):
    s=socket.socket(socket.AF_UNIX);s.settimeout(3);s.connect(S);s.sendall((json.dumps(c)+"\n").encode())
    r=s.makefile().readline();s.close();return json.loads(r)
D="/dev/shm/ludus-tempo";os.makedirs(D,exist_ok=True)
for f in os.listdir(D): os.remove(f"{D}/{f}")
log=[];stop=False;t0=time.monotonic()
def shots():
    i=0
    while not stop:
        a=time.monotonic();r=call({"id":1,"cmd":"snap","path":f"{D}/{i:04d}.png"});b=time.monotonic()
        log.append(("snap",i,round((a-t0)*1000),round((b-a)*1000),r.get("frame")));i+=1
th=threading.Thread(target=shots);th.start();time.sleep(.3)
for i in range(n):
    a=time.monotonic();r=call({"id":1,"cmd":"act","lan":f"{key}:{dur}"});b=time.monotonic()
    log.append(("act",i,round((a-t0)*1000),round((b-a)*1000),r.get("ok"),r.get("error")))
    time.sleep(max(0,gap/1000))
time.sleep(.6);stop=True;th.join()
json.dump(log,open(f"{D}/log.json","w"))
print([l for l in log if l[0]=="act"][:4]);print([l for l in log if l[0]=="snap"][:5],sum(l[0]=="snap" for l in log))
