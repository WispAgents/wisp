import http.client,time,sys,glob,os,uuid,re,statistics as st,numpy as np,soundfile as sf,sherpa_onnx as s
P={"100M":4881,"18M":4882,"7M":4883}
T=["Good catch. I'll count tries per account as well as per address, then run the tests.","Yep, I can hear you.","I rebased the worktree onto origin main, renamed useAuth to useSession, and 3 of 48 tests failed with a 404. The rest is on your screen."]
def go(port,text,voice):
  b=uuid.uuid4().hex; body="".join(f'--{b}\r\nContent-Disposition: form-data; name="{k}"\r\n\r\n{v}\r\n' for k,v in(("text",text),("voice_url",voice)))+f"--{b}--\r\n"
  c=http.client.HTTPConnection("localhost",port,timeout=20); t=time.time(); c.request("POST","/tts",body.encode(),{"Content-Type":f"multipart/form-data; boundary={b}"}); r=c.getresponse()
  if r.status!=200: raise SystemExit((r.status,r.read()[:300]))
  d=b"";first=None;slack=9.
  while x:=r.read1(65536):
    d+=x; n=(len(d)-44)/48000
    if n>0:
      now=time.time()-t
      if first is None: first=now
      else: slack=min(slack,before-(now-first))   # sound still unplayed when the next piece came
      before=n
  return first,time.time()-t,np.frombuffer(d[44:len(d)-len(d)%2],"<i2").astype("f4")/32768,slack
p=glob.glob(os.path.expanduser("~/.wisp/voice/models/*moonshine*"))[0]
R=s.OfflineRecognizer.from_moonshine_v2(encoder=p+"/encoder_model.ort",decoder=p+"/decoder_model_merged.ort",tokens=p+"/tokens.txt",num_threads=2)
def hear(a):
  x=R.create_stream(); x.accept_waveform(24000,a); R.decode_stream(x); return x.result.text
for m,port in [(k,P[k]) for k in sys.argv[1:]]:
  go(port,"Hi.","marius")
  F=[]
  for i,t in enumerate(T):
    rs=[go(port,t,"marius") for _ in range(5)]; F+=[r[0] for r in rs]; f,tot,a,sl=rs[-1]
    lead=np.argmax(np.abs(a)>.02)/24000
    sf.write(f"out/{m}-{i}.wav",a,24000)
    print(f"{m} #{i}: first {st.median(r[0] for r in rs)*1000:.0f} ms (+{lead*1000:.0f} ms quiet) whole {tot:.2f}s for {len(a)/24000:.1f}s, least slack {min(r[3] for r in rs)*1000:.0f} ms | {hear(a)}",flush=True)
  print(f"{m} ALL first-sound p50 {st.median(F)*1000:.0f} max {max(F)*1000:.0f} ms; RSS {max(map(int,os.popen('ps -o rss= -p $(lsof -tiTCP:%d -sTCP:LISTEN | paste -sd, -)'%port).read().split()))//1024} MB")
