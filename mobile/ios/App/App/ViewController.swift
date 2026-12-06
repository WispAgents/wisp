import Capacitor
import UIKit
import WebKit

/// Capacitor's view controller with the app's own plugins registered (SceneDelegate makes it). Plugins
/// from npm are found through capacitor.config.json's list; the app's own Swift plugins are registered here.
class ViewController: CAPBridgeViewController {
    override open func capacitorDidLoad() {
        bridge?.registerPluginInstance(WispSshPlugin())
        // LocalNotifications: the page's notes (NotificationsPlugin.swift)
        bridge?.registerPluginInstance(NotificationsPlugin())
        // IOS-08: the system's page colour under the first frames, light or dark, so the launch never goes black or
        // white between the launch screen and the page's first paint
        webView?.isOpaque = false
        webView?.backgroundColor = .systemBackground
        webView?.scrollView.backgroundColor = .systemBackground
        // IOS-28: the launch screen's mark stays over the page until it has drawn its first screen (the page says so:
        // `wispPainted`, two frames after its first render, as Android's MainActivity.painted), never a blank second of
        // white on a first launch. A page that never says goes after LAUNCH_CAP seconds anyway
        holdLaunchScreen()
        // IOS-03: the page ends where the keyboard begins, as Android's WebView does (adjustResize). WebKit alone keeps
        // the page full height and pans the whole document up under the keyboard: the header and transcript left the
        // screen and an empty band sat between the composer and the keyboard.
        let nc = NotificationCenter.default
        nc.addObserver(self, selector: #selector(keyboardWillChange(_:)), name: UIResponder.keyboardWillChangeFrameNotification, object: nil)
        nc.addObserver(self, selector: #selector(keyboardWillChange(_:)), name: UIResponder.keyboardWillHideNotification, object: nil)
        nc.addObserver(self, selector: #selector(keyboardDidChange), name: UIResponder.keyboardDidShowNotification, object: nil)
        // IOS-21: with the page ending at the keyboard, the window shows around the keyboard's floating accessory bar:
        // it takes the page's own canvas colour (WebKit's colour under the page: New task's grey, a task's white, dark)
        canvas = webView?.observe(\.underPageBackgroundColor, options: [.initial, .new]) { [weak self] wv, _ in
            self?.paintCanvas(wv.underPageBackgroundColor)
        }
    }

    private var canvas: NSKeyValueObservation?

    /// The launch screen's copy over the page until its first paint (IOS-28)
    private var launchCover: UIView?
    private static let launchCap: TimeInterval = 6

    private func holdLaunchScreen() {
        guard let host = view else { return }
        let cover = UIView(frame: host.bounds)
        cover.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        cover.backgroundColor = .systemBackground
        let mark = UIImageView(image: UIImage(named: "Splash"))
        mark.contentMode = .scaleAspectFit
        mark.translatesAutoresizingMaskIntoConstraints = false
        cover.addSubview(mark)
        NSLayoutConstraint.activate([
            mark.widthAnchor.constraint(equalToConstant: 128),
            mark.heightAnchor.constraint(equalToConstant: 128),
            mark.centerXAnchor.constraint(equalTo: cover.centerXAnchor),
            mark.centerYAnchor.constraint(equalTo: cover.centerYAnchor),
        ])
        host.addSubview(cover)
        launchCover = cover
        webView?.configuration.userContentController.add(PaintedHandler { [weak self] in self?.dropLaunchScreen() }, name: "wispPainted")
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.launchCap) { [weak self] in self?.dropLaunchScreen() }
    }

    private func dropLaunchScreen() {
        guard let cover = launchCover else { return }
        launchCover = nil
        webView?.configuration.userContentController.removeScriptMessageHandler(forName: "wispPainted")
        UIView.animate(withDuration: 0.15, animations: { cover.alpha = 0 }, completion: { _ in cover.removeFromSuperview() })
    }

    private func paintCanvas(_ c: UIColor?) {
        guard let c else { return }
        view.window?.backgroundColor = c
        view.superview?.backgroundColor = c
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        paintCanvas(webView?.underPageBackgroundColor)
    }

    /// How much of the window the keyboard covers now (0: none, or a floating / hardware keyboard).
    private var keyboard: CGFloat = 0

    @objc private func keyboardWillChange(_ n: Notification) {
        guard let window = view.window else { return }
        var cover: CGFloat = 0
        if n.name != UIResponder.keyboardWillHideNotification, let end = (n.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? NSValue)?.cgRectValue {
            let frame = window.convert(end, from: window.screen.coordinateSpace)
            // a floating keyboard (iPad) or one off screen covers nothing: only one docked at the bottom resizes
            if frame.maxY >= window.bounds.maxY - 1 { cover = max(0, window.bounds.maxY - frame.minY) }
        }
        // the band around the keyboard's floating accessory bar is the window: it takes the colour the page draws at its
        // bottom edge (New task's grouped grey, a reply box's bar, dark), read off the page itself. WebKit's under-page
        // colour is the document's, white under New task's grey sheet (IOS-23: a 78 pt white band, black in dark)
        if cover > 0 { paintFromPageBottom() }
        guard cover != keyboard else { return }
        keyboard = cover
        resize()
    }

    // WebKit scrolled the document to show the field before the page got shorter: back to the top, where it fits now
    @objc private func keyboardDidChange() {
        // the page ends at the keyboard now: its new bottom edge is what sits beside the band
        if keyboard > 0 { paintFromPageBottom() }
        guard keyboard > 0, let scroll = webView?.scrollView, scroll.contentOffset.y != 0 else { return }
        scroll.setContentOffset(.zero, animated: false)
    }

    /// One point of the page, 2 pt above its bottom edge at its left, painted on the window around the keyboard (IOS-23).
    private func paintFromPageBottom() {
        guard let wv = webView, wv.bounds.height > 4 else { return }
        let cfg = WKSnapshotConfiguration()
        cfg.rect = CGRect(x: 2, y: wv.bounds.height - 3, width: 1, height: 1)
        cfg.snapshotWidth = 1
        cfg.afterScreenUpdates = false
        wv.takeSnapshot(with: cfg) { [weak self] image, _ in
            guard let self, self.keyboard > 0, let c = image.flatMap(Self.colour(of:)) else { return }
            self.paintCanvas(c)
        }
    }

    /// The colour of a 1×1 image's pixel.
    private static func colour(of image: UIImage) -> UIColor? {
        guard let cg = image.cgImage else { return nil }
        var px = [UInt8](repeating: 0, count: 4)
        let drawn = px.withUnsafeMutableBytes { buf -> Bool in
            guard let ctx = CGContext(data: buf.baseAddress, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return false }
            ctx.draw(cg, in: CGRect(x: 0, y: 0, width: 1, height: 1))
            return true
        }
        guard drawn, px[3] > 0 else { return nil }
        return UIColor(red: CGFloat(px[0]) / 255, green: CGFloat(px[1]) / 255, blue: CGFloat(px[2]) / 255, alpha: 1)
    }

    private func resize() {
        guard let window = view.window, let webView else { return }
        var f = window.bounds
        f.size.height -= keyboard
        webView.frame = f
    }

    // a layout pass (rotation, a split view) puts the root view back to the whole window: the keyboard's share stays off
    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        if keyboard > 0, let window = view.window, view.frame.height != window.bounds.height - keyboard { resize() }
    }
}

/// The page's `wispPainted` message, held weakly: a script message handler is retained by the web view's content controller.
private final class PaintedHandler: NSObject, WKScriptMessageHandler {
    private let painted: () -> Void
    init(_ painted: @escaping () -> Void) { self.painted = painted }
    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) { painted() }
}
