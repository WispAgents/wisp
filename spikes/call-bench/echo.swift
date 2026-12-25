import AVFoundation
setvbuf(stdout, nil, _IONBF, 0)
// echo <speech.wav> <out.wav> <vp|raw>: plays it, records the microphone as 16 kHz mono
let a = CommandLine.arguments, vp = a[3] == "vp"
switch AVCaptureDevice.authorizationStatus(for: .audio) { case .authorized: print("mic allowed"); case .notDetermined: print("mic not asked"); default: print("mic denied"); exit(3) }
let e = AVAudioEngine(), p = AVAudioPlayerNode()
if vp { try e.inputNode.setVoiceProcessingEnabled(true) }
let f = try AVAudioFile(forReading: URL(fileURLWithPath: a[1]))
if vp {
  // what else plays is turned down as little as can be: the call isn't the only sound on this computer
  e.inputNode.voiceProcessingOtherAudioDuckingConfiguration = .init(enableAdvancedDucking: false, duckingLevel: .min)
  e.connect(e.mainMixerNode, to: e.outputNode, format: AVAudioFormat(standardFormatWithSampleRate: 48000, channels: 1))
}
e.attach(p); e.connect(p, to: e.mainMixerNode, format: f.processingFormat)
let inF = e.inputNode.outputFormat(forBus: 0); print("in", inF, "out", e.outputNode.outputFormat(forBus: 0))
let mono = AVAudioFormat(standardFormatWithSampleRate: inF.sampleRate, channels: 1)!, to = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 16000, channels: 1, interleaved: false)!
var t0 = 0
let conv = AVAudioConverter(from: mono, to: to)!
var out: AVAudioFile? = try AVAudioFile(forWriting: URL(fileURLWithPath: a[2]), settings: to.settings)
e.inputNode.installTap(onBus: 0, bufferSize: 4096, format: inF) { b, _ in
  let m = AVAudioPCMBuffer(pcmFormat: mono, frameCapacity: b.frameLength)!; m.frameLength = b.frameLength
  let n = Int(b.frameLength), ch = b.floatChannelData!
  if t0 % 10 == 0 { print("levels", (0..<Int(b.format.channelCount)).map { c in Int(20 * log10(sqrt((0..<n).reduce(Float(0)) { $0 + ch[c][$1] * ch[c][$1] } / Float(n)) + 1e-7)) }) }; t0 += 1
  memcpy(m.floatChannelData![0], ch[0], n * 4)
  let o = AVAudioPCMBuffer(pcmFormat: to, frameCapacity: 8192)!; var given = false
  conv.convert(to: o, error: nil) { _, s in if given { s.pointee = .noDataNow; return nil }; given = true; s.pointee = .haveData; return m }
  if o.frameLength > 0 { try? out?.write(from: o) }
}
e.prepare(); try e.start()
let done = DispatchSemaphore(value: 0)
Thread.sleep(forTimeInterval: 1)
p.scheduleFile(f, at: nil, completionCallbackType: .dataPlayedBack) { _ in done.signal() }; p.play(); if a.count > 4 { p.volume = 0; let q = Process(); q.executableURL = URL(fileURLWithPath: "/usr/bin/afplay"); q.arguments = [a[1]]; try q.run() }; print("playing", p.isPlaying, e.mainMixerNode.outputVolume); fflush(stdout)
_ = done.wait(timeout: .now() + Double(f.length) / f.processingFormat.sampleRate + 5)
Thread.sleep(forTimeInterval: 1); e.inputNode.removeTap(onBus: 0); e.stop(); out = nil; print("done")
