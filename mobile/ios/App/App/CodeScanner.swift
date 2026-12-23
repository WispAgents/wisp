import AVFoundation
import UIKit

/// *Scan a code*: the camera, until it reads one. `{text}`, `{cancelled: true}`, or `{denied: true}` when wisp may not
/// use the camera, as Android's answers.
final class CodeScanner: PhonePart {
    override var calls: [String] { ["scanCode"] }

    @objc func scanCode(_ call: PhoneCall) {
        AVCaptureDevice.requestAccess(for: .video) { ok in
            DispatchQueue.main.async {
                guard ok else { return call.resolve(["denied": true]) }
                guard let over = Phone.shared.screen else { return call.reject("No screen to scan from.") }
                let vc = ScannerController { text in call.resolve(text.map { ["text": $0] } ?? ["cancelled": true]) }
                over.present(vc, animated: true)
            }
        }
    }
}

private final class ScannerController: UIViewController, AVCaptureMetadataOutputObjectsDelegate {
    private let session = AVCaptureSession()
    private let queue = DispatchQueue(label: "wisp.scan")
    private var picture: AVCaptureVideoPreviewLayer?
    private var done: ((String?) -> Void)?

    init(_ done: @escaping (String?) -> Void) {
        self.done = done
        super.init(nibName: nil, bundle: nil)
    }

    @available(*, unavailable) required init?(coder: NSCoder) { nil }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
        let out = AVCaptureMetadataOutput()
        if let camera = AVCaptureDevice.default(for: .video), let input = try? AVCaptureDeviceInput(device: camera),
           session.canAddInput(input), session.canAddOutput(out) {
            session.addInput(input)
            session.addOutput(out)
            out.setMetadataObjectsDelegate(self, queue: .main)
            out.metadataObjectTypes = [.qr]
            let p = AVCaptureVideoPreviewLayer(session: session)
            p.videoGravity = .resizeAspectFill
            view.layer.addSublayer(p)
            picture = p
            say("Point it at the code on your computer")
        } else {
            say("This phone’s camera can’t be used now.")
        }
        let close = UIButton(type: .system)
        close.setTitle("Cancel", for: .normal)
        close.titleLabel?.font = .preferredFont(forTextStyle: .headline)
        close.tintColor = .white
        close.addTarget(self, action: #selector(shut), for: .touchUpInside)
        close.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(close)
        NSLayoutConstraint.activate([
            close.leadingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.leadingAnchor, constant: 20),
            close.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 8),
            close.heightAnchor.constraint(greaterThanOrEqualToConstant: 44),
        ])
    }

    private func say(_ words: String) {
        let l = UILabel()
        l.text = words
        l.font = .preferredFont(forTextStyle: .body)
        l.textColor = .white
        l.textAlignment = .center
        l.numberOfLines = 0
        l.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(l)
        NSLayoutConstraint.activate([
            l.leadingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.leadingAnchor, constant: 24),
            l.trailingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.trailingAnchor, constant: -24),
            l.bottomAnchor.constraint(equalTo: view.safeAreaLayoutGuide.bottomAnchor, constant: -32),
        ])
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        picture?.frame = view.bounds
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        queue.async { [session] in if !session.inputs.isEmpty { session.startRunning() } }
    }

    // however it goes (a code, Cancel, swiped down), it's answered once
    override func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        queue.async { [session] in session.stopRunning() }
        finish(nil)
    }

    private func finish(_ text: String?) {
        done?(text)
        done = nil
    }

    @objc private func shut() { dismiss(animated: true) }

    func metadataOutput(_ output: AVCaptureMetadataOutput, didOutput objects: [AVMetadataObject], from connection: AVCaptureConnection) {
        guard let text = objects.lazy.compactMap({ ($0 as? AVMetadataMachineReadableCodeObject)?.stringValue }).first else { return }
        UINotificationFeedbackGenerator().notificationOccurred(.success)
        finish(text)
        dismiss(animated: true)
    }
}
