import Capacitor
import Foundation
import Security
import UIKit
import WispTunnel

/// The iPhone app's native side of the bundle's bridge (mobile/web/src/bridge.ts), as
/// mobile/android/.../WispSshPlugin.java is Android's (ADR-0173). The first iPhone app reaches wisp
/// Cloud computers (grid): they are kept here, `{id, kind, name, url, grid, computer, account, peer?,
/// push?}`, and a grid computer's device token goes to the Keychain (`token/<id>`), never into the list
/// (ADR-0065 §2). Only connect's answer (Reached) hands the token to the page, per connect.
///
/// SSH computers (ADR-0179) go through SshComputers: the phone's key in the Keychain, a tunnel per computer on
/// Apple's swift-nio-ssh (WispTunnel), and the same calls and `tunnel` events as Android's. They sit behind
/// *SSH computers on this phone* (getSshEnabled/setSshEnabled, off by default): off, connect refuses an SSH computer
/// and the page offers none. No setStayConnected: iOS has no foreground service, so tunnels live while the app is in
/// front and for the background time iOS gives, then close and reconnect on return.
///
/// The page's SecureStore (secureGet/secureSet/secureRemove) is the Keychain too, this device only,
/// never in a backup.
@objc(WispSshPlugin)
public class WispSshPlugin: CAPPlugin, CAPBridgedPlugin {
    public let identifier = "WispSshPlugin"
    public let jsName = "WispSsh"
    public let pluginMethods: [CAPPluginMethod] = [
        CAPPluginMethod(name: "list", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "saveComputer", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "forgetComputer", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "connect", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "disconnect", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "forward", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "trustHostKey", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "getSshEnabled", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "setSshEnabled", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "publicKey", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "leave", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "watchTasks", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "secureGet", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "secureSet", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "secureRemove", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "openExternal", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "openInApp", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "closeInApp", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "share", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "pushToken", returnType: CAPPluginReturnPromise),
    ]

    private static let listKey = "wisp.computers"
    private static let tokenPrefix = "token/"
    private static let sshKey = "wisp.ssh"
    private static let neverKept = ["token", "password"]
    private let lock = NSLock()

    // MARK: computers

    private func readList() -> [[String: Any]] {
        guard let data = UserDefaults.standard.data(forKey: Self.listKey),
              let all = try? JSONSerialization.jsonObject(with: data) as? [[String: Any]] else { return [] }
        return all
    }

    private func writeList(_ all: [[String: Any]]) throws {
        let data = try JSONSerialization.data(withJSONObject: all)
        UserDefaults.standard.set(data, forKey: Self.listKey)
    }

    /// The token into the Keychain, the password nowhere: both leave the object.
    private func keepSecrets(_ o: inout [String: Any]) throws {
        if let token = o["token"] as? String, !token.isEmpty, let id = o["id"] as? String {
            try Keychain.set(Self.tokenPrefix + id, token)
        }
        for k in Self.neverKept { o.removeValue(forKey: k) }
    }

    @objc func list(_ call: CAPPluginCall) {
        lock.lock()
        defer { lock.unlock() }
        call.resolve(["computers": readList()])
    }

    /// Adds it, or merges its fields into the saved one (a learnt peer id, a new token, push paired).
    @objc func saveComputer(_ call: CAPPluginCall) {
        guard var computer: [String: Any] = call.getObject("computer"),
              let id = computer["id"] as? String, !id.isEmpty else {
            call.reject("a computer needs an id")
            return
        }
        lock.lock()
        var all = readList()
        let at = all.firstIndex { ($0["id"] as? String) == id }
        if at == nil && computer["kind"] == nil {
            lock.unlock()
            call.reject("a new computer needs a kind")
            return
        }
        if at != nil { computer.removeValue(forKey: "fingerprint") } // only Trust the new key changes a pin
        var merged: [String: Any]
        do {
            try keepSecrets(&computer)
            if let i = at {
                merged = all[i].merging(computer) { _, new in new }
                all[i] = merged
            } else {
                merged = computer
                all.append(computer)
            }
            try writeList(all)
        } catch {
            lock.unlock()
            call.reject("Couldn’t save it: \(error.localizedDescription)")
            return
        }
        lock.unlock()
        notifyListeners("computers", data: [:])
        call.resolve(merged)
    }

    @objc func forgetComputer(_ call: CAPPluginCall) {
        let id = call.getString("id") ?? ""
        lock.lock()
        let all = readList().filter { ($0["id"] as? String) != id }
        do {
            try writeList(all)
            Keychain.remove(Self.tokenPrefix + id)
        } catch {
            lock.unlock()
            call.reject(error.localizedDescription)
            return
        }
        lock.unlock()
        SshComputers.shared.reach.disconnect(id)
        notifyListeners("computers", data: [:])
        call.resolve()
    }

    private func saved(_ id: String) -> [String: Any]? {
        lock.lock()
        defer { lock.unlock() }
        return readList().first { ($0["id"] as? String) == id }
    }

    @objc func connect(_ call: CAPPluginCall) {
        let id = call.getString("id") ?? ""
        lock.lock()
        let c = readList().first { ($0["id"] as? String) == id }
        lock.unlock()
        guard let c else {
            call.reject("No saved computer \(id).") // forgotten meanwhile
            return
        }
        let name = (c["name"] as? String).flatMap { $0.isEmpty ? nil : $0 } ?? id
        if (c["kind"] as? String) == "ssh" {
            guard Self.sshEnabled else {
                call.reject("Turn on SSH computers on this phone (Computers) to open \(name).")
                return
            }
            SshComputers.shared.connect(id: id, name: name, computer: c, password: call.getString("password")) { r in
                switch r {
                case .success(let reached): call.resolve(reached.dictionary)
                case .failure(let f): call.reject(f.message)
                }
            }
            return
        }
        guard (c["kind"] as? String) == "grid" else {
            call.reject("This app can’t open \(name): update it.")
            return
        }
        // the device token leaves the Keychain only here
        var r: [String: Any] = ["kind": "grid", "base": c["url"] as? String ?? "", "token": Keychain.get(Self.tokenPrefix + id) ?? "", "name": name]
        if let peer = c["peer"] as? String, !peer.isEmpty { r["peer"] = peer }
        call.resolve(r)
    }

    @objc func disconnect(_ call: CAPPluginCall) {
        SshComputers.shared.reach.disconnect(call.getString("id") ?? "") // a grid computer holds nothing open here
        call.resolve()
    }

    /// A My Stuff app on an SSH computer (ADR-0199): its tunnel forwards the app's port too; {port} here. Off the main
    /// thread: binding and opening the forward wait on the network.
    @objc func forward(_ call: CAPPluginCall) {
        let id = call.getString("id") ?? ""
        let port = call.getInt("port") ?? 0
        guard !id.isEmpty, (1...65_535).contains(port) else {
            call.reject("Need a computer and a port.")
            return
        }
        DispatchQueue.global(qos: .userInitiated).async {
            do {
                call.resolve(["port": try SshComputers.shared.reach.forward(id: id, port: port)])
            } catch {
                call.reject(error.localizedDescription)
            }
        }
    }

    /// *Trust the new key*, after the page's confirmation: only the fingerprint the last refused connect showed; a pin
    /// from the QR code is replaced by it.
    @objc func trustHostKey(_ call: CAPPluginCall) {
        let id = call.getString("id") ?? ""
        let fp = call.getString("fingerprint") ?? ""
        guard let c = saved(id), (c["kind"] as? String) == "ssh" else {
            call.reject("No saved computer \(id).")
            return
        }
        guard SshComputers.shared.trust(id: id, computer: c, fingerprint: fp) else {
            call.reject("That isn’t the key this computer showed. Connect again to see it.")
            return
        }
        if !((c["fingerprint"] as? String) ?? "").isEmpty {
            lock.lock()
            var all = readList()
            if let i = all.firstIndex(where: { ($0["id"] as? String) == id }) {
                all[i]["fingerprint"] = fp
                try? writeList(all)
            }
            lock.unlock()
        }
        call.resolve()
    }

    // *SSH computers on this phone* (ADR-0179 §3): off until the person turns it on, while the iPhone's SSH is new.
    private static var sshEnabled: Bool { UserDefaults.standard.bool(forKey: sshKey) }

    @objc func getSshEnabled(_ call: CAPPluginCall) {
        call.resolve(["on": Self.sshEnabled])
    }

    @objc func setSshEnabled(_ call: CAPPluginCall) {
        let on = call.getBool("on") ?? false
        UserDefaults.standard.set(on, forKey: Self.sshKey)
        if !on { SshComputers.shared.reach.stopAll() }
        call.resolve(["on": Self.sshEnabled])
    }

    /// *Copy this phone's key*: `ssh-ed25519 AAAA… wisp-phone` (one key per phone, whichever computer `id` is).
    @objc func publicKey(_ call: CAPPluginCall) {
        do {
            let k = try SshComputers.shared.publicKey()
            call.resolve(["publicKey": k.line, "fingerprint": k.fingerprint])
        } catch {
            call.reject("Couldn’t make this phone’s key: \(error.localizedDescription)")
        }
    }

    // No setStayConnected or getStayConnected: iOS has no foreground service, so the page shows no Stay connected.

    // Android's Back with nothing left to close sends the app behind; an iPhone app never leaves itself.
    @objc func leave(_ call: CAPPluginCall) {
        call.resolve()
    }

    // MARK: SSH tunnels' state for the page (ADR-0179)

    override public func load() {
        SshComputers.shared.onTunnel = { [weak self] id, state, line in
            self?.notifyListeners("tunnel", data: ["id": id, "state": state, "line": line])
        }
    }

    // MARK: tasks still to be heard from (ADR-0178)

    /// {title, text}: the page's words for the open computer's running / asking tasks ('' when none is left). Android
    /// shows them in its foreground service; here they hold background time while the app is behind (TaskWatch), so a
    /// note the page is posting as you leave still goes out. It doesn't keep the page running: WebKit suspends the web
    /// view's process about 3 s after Home whatever time the app holds (IOS-15), so Settings promises notes only while
    /// wisp is open. Push (APNs, which the grid's relay can send) is what reaches a suspended app; it isn't in this build.
    @objc func watchTasks(_ call: CAPPluginCall) {
        TaskWatch.shared.set(call.getString("title") ?? "")
        call.resolve()
    }

    // MARK: the page's SecureStore

    // A reject makes the page answer 'unsupported' and refuse the sign-in, so only on a real failure.
    @objc func secureGet(_ call: CAPPluginCall) {
        let v = Keychain.get(call.getString("key") ?? "")
        call.resolve(["value": v ?? NSNull()])
    }

    @objc func secureSet(_ call: CAPPluginCall) {
        do {
            try Keychain.set(call.getString("key") ?? "", call.getString("value") ?? "")
            call.resolve(["set": true])
        } catch {
            call.reject("Couldn’t seal it: \(error.localizedDescription)")
        }
    }

    @objc func secureRemove(_ call: CAPPluginCall) {
        Keychain.remove(call.getString("key") ?? "")
        call.resolve()
    }

    // MARK: the system's browser and share sheet

    // The grid's sign-in page goes to Safari: Google and others refuse embedded web views.
    @objc func openExternal(_ call: CAPPluginCall) {
        guard let s = call.getString("url"), s.hasPrefix("https://") || s.hasPrefix("http://"), let url = URL(string: s) else {
            call.reject("Not a web address.")
            return
        }
        DispatchQueue.main.async {
            UIApplication.shared.open(url)
            call.resolve()
        }
    }

    /// The sign-in page over the app (IOS-07): Safari's own view controller, as Android's Custom Tab. It shares
    /// nothing with the app's WKWebView and Google accepts it (it refuses embedded web views). The page closes it with
    /// closeInApp once the code is allowed, so the person lands back in the app without switching apps.
    private var inApp: UIViewController?

    /// Safari's view controller for `url`, with SafariServices loaded now. The app doesn't link SafariServices: on the
    /// iOS 27 simulator that framework held every cold start ~1.3 s before the app's first line (IOS-14: launch → the web
    /// view's first request 0.6 s without it, 1.9–2.8 s with it). Only a sign-in needs it, so it loads on the first one.
    private static func safariView(_ url: URL) -> UIViewController? {
        guard dlopen("/System/Library/Frameworks/SafariServices.framework/SafariServices", RTLD_LAZY) != nil,
              let cls = NSClassFromString("SFSafariViewController"), let meta = object_getClass(cls) else { return nil }
        typealias Alloc = @convention(c) (AnyClass, Selector) -> UnsafeMutableRawPointer?
        typealias Make = @convention(c) (UnsafeMutableRawPointer, Selector, NSURL) -> Unmanaged<UIViewController>?
        let allocSel = NSSelectorFromString("alloc")
        let initSel = NSSelectorFromString("initWithURL:")
        guard let allocImp = class_getMethodImplementation(meta, allocSel), let initImp = class_getMethodImplementation(cls, initSel),
              let raw = unsafeBitCast(allocImp, to: Alloc.self)(cls, allocSel) else { return nil }
        // alloc's +1 goes to init (it consumes self), and init's result is ours (+1)
        let safari = unsafeBitCast(initImp, to: Make.self)(raw, initSel, url as NSURL)?.takeRetainedValue()
        safari?.setValue(2, forKey: "dismissButtonStyle") // SFSafariViewControllerDismissButtonStyleCancel
        return safari
    }

    @objc func openInApp(_ call: CAPPluginCall) {
        guard let s = call.getString("url"), s.hasPrefix("https://") || s.hasPrefix("http://"), let url = URL(string: s) else {
            call.reject("Not a web address.")
            return
        }
        DispatchQueue.main.async { [weak self] in
            guard let self, let vc = self.bridge?.viewController else {
                call.reject("No screen to open it from.")
                return
            }
            let show = {
                guard let safari = Self.safariView(url) else {
                    // no Safari view (it can't load): the page goes to Safari itself, as openUrl does
                    UIApplication.shared.open(url)
                    call.resolve()
                    return
                }
                safari.modalPresentationStyle = .pageSheet
                self.inApp = safari
                vc.present(safari, animated: true)
                call.resolve()
            }
            // a second sign-in replaces the first page
            if let old = self.inApp, old.presentingViewController != nil { old.dismiss(animated: false, completion: show) } else { show() }
        }
    }

    @objc func closeInApp(_ call: CAPPluginCall) {
        DispatchQueue.main.async { [weak self] in
            guard let safari = self?.inApp else {
                call.resolve()
                return
            }
            self?.inApp = nil
            if safari.presentingViewController != nil { safari.dismiss(animated: true) }
            call.resolve()
        }
    }

    @objc func share(_ call: CAPPluginCall) {
        let title = call.getString("title") ?? ""
        let text = call.getString("text") ?? ""
        let url = call.getString("url") ?? ""
        let body = text.isEmpty ? url : (url.isEmpty || text.contains(url) ? text : text + "\n" + url)
        if body.isEmpty && title.isEmpty {
            call.reject("Nothing to share.")
            return
        }
        DispatchQueue.main.async { [weak self] in
            guard let vc = self?.bridge?.viewController else {
                call.reject("No screen to share from.")
                return
            }
            let sheet = UIActivityViewController(activityItems: [body.isEmpty ? title : body], applicationActivities: nil)
            if let pop = sheet.popoverPresentationController { // iPad: from the middle of the screen
                pop.sourceView = vc.view
                pop.sourceRect = CGRect(x: vc.view.bounds.midX, y: vc.view.bounds.midY, width: 0, height: 0)
                pop.permittedArrowDirections = []
            }
            vc.present(sheet, animated: true)
            call.resolve(["shared": true])
        }
    }
}

/// Generic passwords under the app's own service, this device only (never in a backup or iCloud Keychain).
enum Keychain {
    private static let service = "dev.trywisp.mobile"

    private static func query(_ key: String) -> [String: Any] {
        [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: service, kSecAttrAccount as String: key]
    }

    static func get(_ key: String) -> String? {
        var q = query(key)
        q[kSecReturnData as String] = true
        q[kSecMatchLimit as String] = kSecMatchLimitOne
        var out: AnyObject?
        guard SecItemCopyMatching(q as CFDictionary, &out) == errSecSuccess, let data = out as? Data else { return nil }
        return String(data: data, encoding: .utf8)
    }

    static func set(_ key: String, _ value: String) throws {
        let data = Data(value.utf8)
        let update: [String: Any] = [kSecValueData as String: data]
        var status = SecItemUpdate(query(key) as CFDictionary, update as CFDictionary)
        if status == errSecItemNotFound {
            var add = query(key)
            add[kSecValueData as String] = data
            add[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
            status = SecItemAdd(add as CFDictionary, nil)
        }
        guard status == errSecSuccess else {
            throw NSError(domain: NSOSStatusErrorDomain, code: Int(status), userInfo: [NSLocalizedDescriptionKey: SecCopyErrorMessageString(status, nil) as String? ?? "Keychain error \(status)"])
        }
    }

    static func remove(_ key: String) {
        SecItemDelete(query(key) as CFDictionary)
    }
}
