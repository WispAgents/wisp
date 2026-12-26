import glob,time,io,numpy as np,soundfile as sf,onnxruntime as ort,statistics as st
from transformers import WhisperFeatureExtractor
fe=WhisperFeatureExtractor(chunk_length=8); so=ort.SessionOptions(); so.intra_op_num_threads=2; so.inter_op_num_threads=1
S=ort.InferenceSession("m/turn.onnx",so); X=[];T=[];FT=[]
for f in glob.glob("turn/*"):
  a,r=sf.read(f,dtype="float32"); a=a if a.ndim==1 else a.mean(1)
  if r!=16000: a=np.interp(np.arange(int(len(a)*16000/r))*r/16000,np.arange(len(a)),a).astype("f4")
  a=a[-128000:]; t=time.time(); a=np.pad(a,(128000-len(a),0)) if len(a)<128000 else a
  x=fe(a,sampling_rate=16000,return_tensors="np",padding="max_length",max_length=128000,truncation=True,do_normalize=True).input_features.astype("f4"); m=time.time()
  p=float(S.run(None,{"input_features":x})[0].ravel()[0]); T.append((time.time()-m)*1e3); FT.append((m-t)*1e3); X.append((p,int(f[-1])))
n1=sum(y for _,y in X); n0=len(X)-n1
print(f"{len(X)} clips, {n1} finished, {n0} not; model {st.median(T):.0f} ms, features {st.median(FT):.0f} ms")
for th in(.3,.5,.7,.8,.9): print(th,f"cut off {sum(p>th and not y for p,y in X)/n0:.1%} of unfinished, waited on {sum(p<=th and y for p,y in X)/n1:.1%} of finished")
