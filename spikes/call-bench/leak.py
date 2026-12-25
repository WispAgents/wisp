# each sound the microphone picked up: is it what we were playing then? phase match at its own time against other times
import numpy as np,soundfile as sf
a,r=sf.read('out/echo-10min.wav',dtype='f4'); s,q=sf.read('out/long.wav',dtype='f4'); s=s if s.ndim==1 else s[:,0]
s=np.interp(np.arange(int(len(s)*16000/q))*q/16000,np.arange(len(s)),s).astype('f4')
def m(x,y):
  n=2**int(np.ceil(np.log2(len(x)+len(y)))); X=np.fft.rfft(x,n)*np.conj(np.fft.rfft(y,n)); c=np.abs(np.fft.irfft(X/(np.abs(X)+1e-9),n)); return c.max()/np.median(c)
seg=[(24.2,.5),(100.9,2),(185,4.6),(198.7,1.3),(273,1.4),(292.6,.8),(310.5,.9),(315.5,1.8),(390.1,3.4),(422.8,1.8),(553.6,1.9),(573.7,.8)]
for t,d in seg:
  x=a[int(t*16000):int((t+d)*16000)]; w=lambda k:s[max(0,int((k-3)*16000)):int((k+d+1)*16000)]
  print(f"{t:6.1f}s level {20*np.log10(x.std()+1e-9):.0f} dB  match {m(x,w(t)):.0f}  elsewhere {[round(float(m(x,w(k)))) for k in (45,150,250,350,500)]}")
b,_=sf.read('out/echo-raw.wav',dtype='f4'); t,q=sf.read('out/t1.wav',dtype='f4'); t=np.interp(np.arange(int(len(t)*16000/q))*q/16000,np.arange(len(t)),t)
print("known echo (no canceller): match",round(float(m(b[int(5.8*16000):int(8*16000)],t))),"elsewhere",round(float(m(b[int(5.8*16000):int(8*16000)],s[100*16000:108*16000]))))
