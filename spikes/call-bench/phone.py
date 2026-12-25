"""A real call with a running wisp, without a microphone or a speaker: says clips into the call as an app would, plays the
answer against a clock, and times it.
usage: phone.py <wisp url> <out dir> [--task ID | --cwd DIR] <clip.wav | wait:SECONDS | over:clip.wav>...
  a clip is said once the line is quiet; `over:` is said 1 s into the next thing the agent says; `wait:` lets helpers report"""
import sys,json,time,threading,base64,http.client,urllib.parse,uuid,numpy as np,soundfile as sf
url,out,*rest=sys.argv[1:]; u=urllib.parse.urlparse(url)
H={"content-type":"application/json"}; a={"agent":"claude"}
if rest[0]=="--task": a={"task":rest[1]}; rest=rest[2:]
elif rest[0]=="--cwd": a["cwd"]=rest[1]; rest=rest[2:]
def post(p,b,raw=False,c=None):
  c=c or http.client.HTTPConnection(u.hostname,u.port,timeout=60); c.request("POST",p,b if raw else json.dumps(b),{"content-type":"application/octet-stream"} if raw else {**H,"idempotency-key":uuid.uuid4().hex}); r=c.getresponse(); d=r.read()
  if r.status>=300: raise RuntimeError((p,r.status,d[:400]))
  return json.loads(d or b"null")
def cmd(n,b):
  r=post("/api/cmd",{"cmd":n,"args":b})
  if not r.get("ok"): raise SystemExit((n,r))
  return r["result"]
t0=time.time(); now=lambda: time.time()-t0
r=cmd("call.start",a); cid=r["line"]; print(f"call {r['id']} asked in {now():.2f}s",flush=True)
L=threading.Lock(); st={"state":None,"ready":None,"ended":None,"last":0.}; log=[]; play=[]; sent=[]; helpers=[]
snd={}; paused=[False]; heard_to=[0.]
def player():
  """plays in real time: a sentence starts when the one before it ended"""
  while not st["ended"]:
    time.sleep(.01)
    with L:
      if not play or paused[0]: continue
      n=play[0]; s=snd[n]
      if s["t"] is None:
        if not s["pcm"] and not s["last"]: continue
        s["t"]=time.time(); s["left"]=s.get("left",0); log.append((now(),"PLAYS",n,s["text"]))
      s["pos"]+= .01*1.0
      if s["last"] and s["pos"]>=len(s["pcm"])/48000: play.pop(0); done=n; st["last"]=now()
      else: continue
    threading.Thread(target=post,args=(f"/api/call/{cid}/played/{done}",{}),daemon=True).start()
def stream():
  c=http.client.HTTPConnection(u.hostname,u.port,timeout=120); c.request("GET",f"/api/call/{cid}",headers=H); r=c.getresponse()
  if r.status!=200: raise SystemExit((r.status,r.read()[:300]))
  for l in r:
    if not l.startswith(b"data: "): continue
    d=json.loads(l[6:]); k=d["type"]
    with L:
      if k=="say": snd[d["n"]]={"pcm":b"","text":d["text"],"t":None,"last":False,"pos":0.}; play.append(d["n"])
      elif k=="audio":
        s=snd.get(d["n"])
        if s: s["pcm"]+=base64.b64decode(d["pcm"]); s["last"]=d["last"]
      elif k in("pause","resume"): paused[0]=k=="pause"; log.append((now(),k.upper()))
      elif k=="hush": play.clear(); paused[0]=False; log.append((now(),"HUSH"))
      elif k=="state": st["state"]=d["state"]; log.append((now(),"state",d["state"]))
      elif k=="words" and not d["sent"]: log.append((now(),"  hears",d["text"]))
      elif k=="words": sent.append(now()); log.append((now(),"USER",d["text"]))
      elif k=="ready": st["ready"]=now(); log.append((now(),"ready"))
      elif k=="helpers": helpers[:]=d["helpers"]; log.append((now(),"helpers",[(h["name"],h["state"]) for h in helpers]))
      elif k=="ended": st["ended"]=d["why"]; log.append((now(),"ended",d["why"]))
def show():
  i=0
  while not st["ended"] or i<len(log):
    while i<len(log): print(f"{log[i][0]:7.2f}",*log[i][1:],flush=True); i+=1
    time.sleep(.05)
for f in (stream,player): threading.Thread(target=f,daemon=True).start()
sh=threading.Thread(target=show,daemon=True); sh.start()
mic=http.client.HTTPConnection(u.hostname,u.port,timeout=10); q=[]; ends=[]
def pump():
  """the microphone never stops: quiet is sound too"""
  nxt=time.time()
  while not st["ended"]:
    if st["ready"]:
      with L: d=q.pop(0) if q else np.random.default_rng(0).integers(-8,8,1600).astype("<i2").tobytes()
      if isinstance(d,float): ends.append(now()); continue
      try: post(f"/api/call/{cid}/audio",d,True,mic)
      except Exception as e: print("mic",e); return
    nxt+=.1; time.sleep(max(0,nxt-time.time()))
threading.Thread(target=pump,daemon=True).start()
def clip(f):
  x,r=sf.read(f,dtype="f4"); x=x if x.ndim==1 else x[:,0]; x=np.interp(np.arange(int(len(x)*16000/r))*r/16000,np.arange(len(x)),x); w=np.nonzero(np.abs(x)>.02)[0]; x=(x[w[0]:w[-1]]*32000).astype("<i2")
  with L: q.extend([x[i:i+1600].tobytes() for i in range(0,len(x),1600)]+[1.0])
def quiet(t=60):
  end=time.time()+t
  while time.time()<end and not st["ended"]:
    if st["ready"] and st["state"] in("listening",) and not play and now()-st["last"]>.8: return
    time.sleep(.05)
for x in rest:
  if st["ended"]: break
  if x.startswith("wait:"):
    e=time.time()+float(x[5:])
    while time.time()<e and not st["ended"]: time.sleep(.1)
  elif x.startswith("over:"):
    n=len([1 for l in log if l[1]=="PLAYS"]); e=time.time()+40
    while time.time()<e and len([1 for l in log if l[1]=="PLAYS"])<=n: time.sleep(.02)
    time.sleep(1); log.append((now(),"(cutting in)")); clip(x[5:]); time.sleep(3)
  else:
    quiet(); n=len(sent); clip(x); e=time.time()+30
    while time.time()<e and len(sent)<=n and not st["ended"]: time.sleep(.05)
    time.sleep(.3)
quiet(40); cmd("call.end",{"line":cid}); time.sleep(1); sh.join(2)
print("\nyou stop talking -> your words go -> its voice starts")
for e in ends:
  s=next((x for x in sent if x>e-.5),None); p=next((l for l in log if l[1]=="PLAYS" and l[0]>(s or 1e9)),None)
  if s and p: print(f"  {s-e:5.2f}s  +{p[0]-s:5.2f}s  = {p[0]-e:5.2f}s   \"{p[3][:70]}\"")
try:
  whole=np.concatenate([np.frombuffer(s["pcm"],"<i2") for s in snd.values()] or [np.zeros(1,"<i2")]); sf.write(out+"/agent.wav",whole,24000)
except Exception as e: print(e)
