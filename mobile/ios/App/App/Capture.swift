import AVFoundation
import UIKit
import UniformTypeIdentifiers

/// The camera for a picture that goes with a prompt, and the microphone for what's said into it. The words are made on
/// the computer (ADR-0220): only the sound leaves here.
final class Capture: PhonePart, UIImagePickerControllerDelegate, UINavigationControllerDelegate {
    override var calls: [String] { ["picture", "listen", "talk", "say"] }

    // MARK: a picture

    private var asked: PhoneCall?

    /// `{path}` in the app's temporary folder, `{cancelled: true}`, or `{denied: true}`.
    @objc func picture(_ call: PhoneCall) {
        guard UIImagePickerController.isSourceTypeAvailable(.camera) else { return call.reject("This phone has no camera to use now.") }
        AVCaptureDevice.requestAccess(for: .video) { ok in
            DispatchQueue.main.async {
                guard ok else { return call.resolve(["denied": true]) }
                guard let over = Phone.shared.screen else { return call.reject("No screen to show the camera on.") }
                self.asked?.resolve(["cancelled": true])
                self.asked = call
                let c = UIImagePickerController()
                c.sourceType = .camera
                c.mediaTypes = [UTType.image.identifier, UTType.movie.identifier]
                c.delegate = self
                over.present(c, animated: true)
            }
        }
    }

    func imagePickerControllerDidCancel(_ c: UIImagePickerController) {
        c.dismiss(animated: true)
        asked?.resolve(["cancelled": true])
        asked = nil
    }

    func imagePickerController(_ c: UIImagePickerController, didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]) {
        c.dismiss(animated: true)
        guard let call = asked else { return }
        asked = nil
        if let film = info[.mediaURL] as? URL { return call.resolve(["path": film.path]) }
        guard let shot = info[.originalImage] as? UIImage else { return call.resolve(["cancelled": true]) }
        DispatchQueue.global(qos: .userInitiated).async {
            let f = DateFormatter()
            f.locale = Locale(identifier: "en_US_POSIX")
            f.dateFormat = "yyyy-MM-dd HH.mm.ss"
            let to = FileManager.default.temporaryDirectory.appendingPathComponent("Picture \(f.string(from: Date())).jpg")
            do {
                guard let d = shot.jpegData(compressionQuality: 0.85) else { throw CocoaError(.fileWriteUnknown) }
                try d.write(to: to)
                call.resolve(["path": to.path])
            } catch {
                call.reject("The picture couldn’t be kept: \(error.localizedDescription)")
            }
        }
    }

    // MARK: what's said

    private let engine = AVAudioEngine()
    private var on = false

    override func load() {
        let c = NotificationCenter.default
        // a call came in, or the headphones went: what was said so far stays
        c.addObserver(forName: AVAudioSession.interruptionNotification, object: nil, queue: .main) { [weak self] n in
            let began = (n.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt) == AVAudioSession.InterruptionType.began.rawValue
            if began { self?.lost() }
        }
        c.addObserver(forName: .AVAudioEngineConfigurationChange, object: engine, queue: .main) { [weak self] _ in self?.lost() }
    }

    /// `{on}`: listens until told not to. `{denied: true}` when wisp may not.
    @objc func listen(_ call: PhoneCall) {
        guard call.getBool("on") ?? false else {
            DispatchQueue.main.async { self.hush() }
            return call.resolve([:])
        }
        AVAudioSession.sharedInstance().requestRecordPermission { ok in
            DispatchQueue.main.async {
                guard ok else { return call.resolve(["denied": true]) }
                do {
                    try self.start()
                    call.resolve([:])
                } catch {
                    self.hush()
                    call.reject("The microphone can’t be used now: \(error.localizedDescription)")
                }
            }
        }
    }

    private func start() throws {
        hush()
        let s = AVAudioSession.sharedInstance()
        try s.setCategory(.record, mode: .measurement, options: [.allowBluetoothHFP])
        try s.setActive(true)
        let from = engine.inputNode
        let format = from.outputFormat(forBus: 0)
        guard format.sampleRate > 0, format.channelCount > 0 else { throw CocoaError(.featureUnsupported) }
        let rate = UInt32(format.sampleRate)
        on = true
        from.installTap(onBus: 0, bufferSize: 2048, format: format) { b, _ in
            // the first channel is the one that hears
            guard let x = b.floatChannelData?[0], b.frameLength > 0 else { return }
            wispPhoneSound(rate, x, Int(b.frameLength))
        }
        engine.prepare()
        try engine.start()
    }

    private func hush() {
        guard on else { return }
        on = false
        engine.inputNode.removeTap(onBus: 0)
        engine.stop()
        // whatever was playing goes on
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }

    private func lost() {
        guard on else { return }
        hush()
        wispPhoneSound(0, nil, 0)
    }

    // MARK: a call (ADR-0242)

    private var line: AVAudioEngine?

    /// `{on}`: hears and speaks at once until told not to, with what it plays taken out of what it hears.
    /// `{denied: true}` when wisp may not. A route that changes (headphones) or a phone call stops the engine: the app
    /// hears nothing then, and asks for this again.
    @objc func talk(_ call: PhoneCall) {
        guard call.getBool("on") ?? false else {
            DispatchQueue.main.async { self.hangUp() }
            return call.resolve([:])
        }
        AVAudioSession.sharedInstance().requestRecordPermission { ok in
            DispatchQueue.main.async {
                guard ok else { return call.resolve(["denied": true]) }
                do {
                    try self.converse()
                    call.resolve([:])
                } catch {
                    self.hangUp()
                    call.reject("The microphone can’t be used now: \(error.localizedDescription)")
                }
            }
        }
    }

    private func converse() throws {
        hush()
        line?.stop()
        voice?.stop()
        voice = nil
        let s = AVAudioSession.sharedInstance()
        // out loud: a call with an agent isn't held to the ear
        try s.setCategory(.playAndRecord, mode: .voiceChat, options: [.allowBluetoothHFP, .defaultToSpeaker])
        try s.setActive(true)
        let e = AVAudioEngine()
        line = e
        let from = e.inputNode
        try from.setVoiceProcessingEnabled(true)
        let rate = 48_000.0
        guard let one = AVAudioFormat(standardFormatWithSampleRate: rate, channels: 1) else { throw CocoaError(.featureUnsupported) }
        let says = speaker(one, rate)
        e.attach(says)
        e.connect(says, to: e.mainMixerNode, format: one)
        let format = from.outputFormat(forBus: 0)
        guard format.sampleRate > 0, format.channelCount > 0 else { throw CocoaError(.featureUnsupported) }
        let hears = UInt32(format.sampleRate)
        from.installTap(onBus: 0, bufferSize: 1024, format: format) { b, _ in
            guard let x = b.floatChannelData?[0], b.frameLength > 0 else { return }
            wispPhoneSound(hears, x, Int(b.frameLength))
        }
        e.prepare()
        try e.start()
    }

    /// What the app says next, as the engine asks for it.
    private func speaker(_ one: AVAudioFormat, _ rate: Double) -> AVAudioSourceNode {
        AVAudioSourceNode(format: one) { _, _, n, list in
            let out = UnsafeMutableAudioBufferListPointer(list)
            guard let to = out.first?.mData?.assumingMemoryBound(to: Float.self) else { return noErr }
            if !wispPhoneSpeak(UInt32(rate), to, Int(n)) { to.update(repeating: 0, count: Int(n)) }
            return noErr
        }
    }

    // MARK: a voice heard before it's picked (ADR-0271)

    private var voice: AVAudioEngine?

    /// `{on}`: plays what the app says until told not to. The microphone isn't used, so it isn't asked for.
    @objc func say(_ call: PhoneCall) {
        let on = call.getBool("on") ?? false
        DispatchQueue.main.async {
            // a call has the speaker, and what it plays is the call's
            if self.line != nil { return call.resolve([:]) }
            self.voice?.stop()
            let was = self.voice != nil
            self.voice = nil
            let s = AVAudioSession.sharedInstance()
            guard on else {
                if was { try? s.setActive(false, options: .notifyOthersOnDeactivation) }
                return call.resolve([:])
            }
            do {
                self.hush()
                try s.setCategory(.playback, mode: .spokenAudio, options: [.duckOthers])
                try s.setActive(true)
                let rate = 48_000.0
                guard let one = AVAudioFormat(standardFormatWithSampleRate: rate, channels: 1) else { throw CocoaError(.featureUnsupported) }
                let e = AVAudioEngine()
                let says = self.speaker(one, rate)
                e.attach(says)
                e.connect(says, to: e.mainMixerNode, format: one)
                e.prepare()
                try e.start()
                self.voice = e
                call.resolve([:])
            } catch {
                call.reject("The speaker can’t be used now: \(error.localizedDescription)")
            }
        }
    }

    private func hangUp() {
        guard let e = line else { return }
        line = nil
        e.inputNode.removeTap(onBus: 0)
        e.stop()
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }
}
