import sys,glob,os,numpy as np,soundfile as sf,sherpa_onnx as s
p=glob.glob(os.path.expanduser("~/.wisp/voice/models/*moonshine*"))[0]
R=s.OfflineRecognizer.from_moonshine_v2(encoder=p+"/encoder_model.ort",decoder=p+"/decoder_model_merged.ort",tokens=p+"/tokens.txt",num_threads=2)
for f in sys.argv[1:]:
  a,r=sf.read(f,dtype="float32")
  for th in (.5,.8):
    c=s.VadModelConfig(); c.silero_vad.model=os.path.expanduser("~/.wisp/voice/models/silero_vad.onnx"); c.silero_vad.threshold=th; c.silero_vad.min_silence_duration=.3; c.silero_vad.min_speech_duration=.2; c.sample_rate=16000
    v=s.VoiceActivityDetector(c,buffer_size_in_seconds=900); segs=[]
    for i in range(0,len(a)-512,512):
      v.accept_waveform(a[i:i+512])
    v.flush()
    while not v.empty():
      g=v.front; x=R.create_stream(); y=np.array(g.samples,dtype="f4"); x.accept_waveform(16000,y); R.decode_stream(x)
      segs.append((round(g.start/16000,1),round(len(y)/16000,1),x.result.text)); v.pop()
    print(f"{os.path.basename(f)} {len(a)/16000:.0f}s level {20*np.log10(np.sqrt((a**2).mean())+1e-9):.0f} dB, VAD {th}: {len(segs)} segments, {sum(x[1] for x in segs):.1f}s of voice"); [print("   ",x) for x in segs[:12]]
