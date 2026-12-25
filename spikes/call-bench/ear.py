"""The engine's call commands on real sound: two turns in one call, sent as a microphone would (100 ms pieces, in time).
usage: ear.py <wisp-voice> <models> <clip.wav (any rate)>..."""
import sys,subprocess,threading,time,json,numpy as np,soundfile as sf
b,m,*clips=sys.argv[1:]
p=subprocess.Popen([b,"serve",m],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL)
t0=time.time(); ev=[]
def read():
  for l in p.stdout: ev.append((time.time()-t0,json.loads(l)))
threading.Thread(target=read,daemon=True).start()
def w(s,d=b""): p.stdin.write(s.encode()+b"\n"+d); p.stdin.flush()
def wait(k,since=0,t=10):
  end=time.time()+t
  while time.time()<end:
    for x in ev[since:]:
      if k in x[1] and (k!="voice" or not x[1]["voice"]): return x
    time.sleep(.005)
  raise SystemExit(f"no {k}: {ev[-5:]}")
wait("ready"); w("C c")
for f in clips:
  a,r=sf.read(f,dtype="f4"); a=a if a.ndim==1 else a[:,0]
  a=np.interp(np.arange(int(len(a)*16000/r))*r/16000,np.arange(len(a)),a); n=len(a); last=np.nonzero(np.abs(a)>.02)[0].max()/16000
  a=(np.concatenate([a,np.zeros(16000)])*32767).astype("<i2"); since=len(ev); go=time.time(); judged=None
  for i in range(0,len(a),1600):
    time.sleep(max(0,go+i/16000-time.time())); d=a[i:i+1600].tobytes(); w(f"A c {len(d)}",d)
  q=wait("voice",since); w("J c"); s=time.time()-t0; j=wait("judged",since)
  words=[x[1]["partial"] for x in ev[since:] if "partial" in x[1]]
  first=next(x[0] for x in ev[since:] if x[1].get("voice"))
  print(f"{f.split('/')[-1]}: voice heard {first-(go-t0):.2f}s in, gone {q[0]-(go-t0)-last:.2f}s after the last sound; judged {j[1]['judged']:.3f} in {(j[0]-s)*1000:.0f} ms; {len(words)} updates; words: {words[-1]}"); w("N c"); time.sleep(.1)
w("X c"); p.stdin.close(); print("exit",p.wait(5))
