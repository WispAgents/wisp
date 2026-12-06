import Capacitor
import UIKit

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
        guard cover != keyboard else { return }
        keyboard = cover
        resize()
    }

    // WebKit scrolled the document to show the field before the page got shorter: back to the top, where it fits now
    @objc private func keyboardDidChange() {
        guard keyboard > 0, let scroll = webView?.scrollView, scroll.contentOffset.y != 0 else { return }
        scroll.setContentOffset(.zero, animated: false)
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
