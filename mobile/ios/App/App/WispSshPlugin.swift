import Capacitor
import Foundation
import Security
import UIKit
import UserNotifications

/// The iPhone app's native side of the bundle's bridge (mobile/web/src/bridge.ts), as
/// mobile/android/.../WispSshPlugin.java is Android's (ADR-0173). The first iPhone app reaches wisp
/// Cloud computers (grid): they are kept here, `{id, kind, name, url, grid, computer, account, peer?,
/// push?}`, and a grid computer's device token goes to the Keychain (`token/<id>`), never into the list
/// (ADR-0065 §2). Only connect's answer (Reached) hands the token to the page, per connect.
///
/// SSH computers (an sshj tunnel on Android) aren't in this build: connect refuses them with a reason
/// the page shows, and the list keeps them untouched for a later build.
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
        CAPPluginMethod(name: "leave", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "watchTasks", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "secureGet", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "secureSet", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "secureRemove", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "openExternal", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "openInApp", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "closeInApp", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "share", returnType: CAPPluginReturnPromise),
    ]

    private static let listKey = "wisp.computers"
    private static let tokenPrefix = "token/"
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
        notifyListeners("computers", data: [:])
        call.resolve()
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
        guard (c["kind"] as? String) == "grid" else {
            call.reject("The iPhone app reaches computers through wisp Cloud for now: open \(name) from the desktop app, or add it to wisp Cloud.")
            return
        }
        // the device token leaves the Keychain only here
        var r: [String: Any] = ["kind": "grid", "base": c["url"] as? String ?? "", "token": Keychain.get(Self.tokenPrefix + id) ?? "", "name": name]
        if let peer = c["peer"] as? String, !peer.isEmpty { r["peer"] = peer }
        call.resolve(r)
    }

    @objc func disconnect(_ call: CAPPluginCall) {
        call.resolve() // a grid computer holds nothing open here
    }

    // No trustHostKey, setStayConnected or getStayConnected: this app has no SSH computers, so the page (which reads
    // the methods listed above) offers neither SSH nor Stay connected (IOS-04).

    // Android's Back with nothing left to close sends the app behind; an iPhone app never leaves itself.
    @objc func leave(_ call: CAPPluginCall) {
        call.resolve()
    }

    // MARK: watched tasks and tapped notifications (IOS-06, ADR-0178's iPhone side)

    /// The one the bridge loaded: a tapped notification (NotificationsPlugin) reaches the page through it.
    static weak var shared: WispSshPlugin?

    override public func load() {
        Self.shared = self
        let nc = NotificationCenter.default
        nc.addObserver(self, selector: #selector(wentBehind), name: UIApplication.didEnterBackgroundNotification, object: nil)
        nc.addObserver(self, selector: #selector(cameBack), name: UIApplication.willEnterForegroundNotification, object: nil)
    }

    /// A tapped notification's target (a navigation Target, JSON): kept until the page listens, on a cold start.
    static func opened(_ target: String) {
        shared?.notifyListeners("open", data: ["target": target], retainUntilConsumed: true)
    }

    // iOS has no foreground service (Android's TunnelService). While the page watches tasks (running, asking, waiting
    // on an approval) and the app goes behind, it asks iOS for the little time an app may finish work in, so a note the
    // page is posting as you leave still goes out. It doesn't keep the page running: WebKit suspends the web view's
    // process about 3 s after Home whatever time the app holds (IOS-15), so Settings promises notes only while wisp is
    // open. Push (APNs, which the grid's relay can send) is what reaches a suspended app; it isn't in this build.
    private var watching = false
    private var behind: UIBackgroundTaskIdentifier = .invalid

    @objc func watchTasks(_ call: CAPPluginCall) {
        let on = !(call.getString("title") ?? "").isEmpty
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            self.watching = on
            if !on { self.endBehind() } else if UIApplication.shared.applicationState == .background { self.beginBehind() }
        }
        call.resolve()
    }

    @objc private func wentBehind() {
        if watching { beginBehind() }
    }

    @objc private func cameBack() {
        endBehind()
    }

    private func beginBehind() {
        guard behind == .invalid else { return }
        behind = UIApplication.shared.beginBackgroundTask(withName: "wisp.watch") { [weak self] in self?.endBehind() }
    }

    private func endBehind() {
        guard behind != .invalid else { return }
        UIApplication.shared.endBackgroundTask(behind)
        behind = .invalid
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

/// The page's notifications, as Android's Notifications.java: the same name and shapes as @capacitor/local-notifications
/// (`schedule {notifications: [{id, title, body, extra}]}`, `removeDelivered`, `checkPermissions`/`requestPermissions`
/// answering `{display}`), so @wisp/shell's capacitorPlatform needs nothing iPhone-specific, without the npm plugin
/// (it would be Android's too, where this name is already taken). `id` is the note's tag (a task's id): a later note
/// under it replaces the earlier one. `extra` is where a tap goes; the tap reaches the page as WispSsh's `open` (IOS-06).
@objc(NotificationsPlugin)
public class NotificationsPlugin: CAPPlugin, CAPBridgedPlugin, NotificationHandlerProtocol {
    public let identifier = "NotificationsPlugin"
    public let jsName = "LocalNotifications"
    public let pluginMethods: [CAPPluginMethod] = [
        CAPPluginMethod(name: "schedule", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "removeDelivered", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "checkPermissions", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "requestPermissions", returnType: CAPPluginReturnPromise),
    ]

    override public func load() {
        bridge?.notificationRouter.localNotificationHandler = self
    }

    private static func tag(_ v: Any?, _ i: Int) -> String {
        if let s = v as? String, !s.isEmpty { return s }
        if let n = v as? NSNumber { return n.stringValue }
        return "wisp-\(i)"
    }

    @objc func schedule(_ call: CAPPluginCall) {
        let list = call.getArray("notifications") ?? []
        var ids: [[String: Any]] = []
        for (i, item) in list.enumerated() {
            guard let n = item as? [String: Any] else { continue }
            let tag = Self.tag(n["id"], i)
            let content = UNMutableNotificationContent()
            content.title = (n["title"] as? String) ?? "wisp"
            content.body = (n["body"] as? String) ?? ""
            content.sound = .default
            content.threadIdentifier = tag
            if let extra = n["extra"], !(extra is NSNull), JSONSerialization.isValidJSONObject(extra),
               let data = try? JSONSerialization.data(withJSONObject: extra), let target = String(data: data, encoding: .utf8) {
                content.userInfo = ["target": target]
            }
            UNUserNotificationCenter.current().add(UNNotificationRequest(identifier: tag, content: content, trigger: nil))
            ids.append(["id": tag])
        }
        call.resolve(["notifications": ids])
    }

    @objc func removeDelivered(_ call: CAPPluginCall) {
        let tags = (call.getArray("notifications") ?? []).enumerated().compactMap { i, n in (n as? [String: Any]).map { Self.tag($0["id"], i) } }
        UNUserNotificationCenter.current().removeDeliveredNotifications(withIdentifiers: tags)
        call.resolve()
    }

    private func display(_ call: CAPPluginCall) {
        UNUserNotificationCenter.current().getNotificationSettings { s in
            let d: String
            switch s.authorizationStatus {
            case .authorized, .provisional, .ephemeral: d = "granted"
            case .denied: d = "denied"
            default: d = "prompt"
            }
            call.resolve(["display": d])
        }
    }

    @objc override public func checkPermissions(_ call: CAPPluginCall) {
        display(call)
    }

    @objc override public func requestPermissions(_ call: CAPPluginCall) {
        UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge]) { [weak self] _, _ in
            self?.display(call)
        }
    }

    // In front: the banner shows too (the page posts only for a task you aren't looking at).
    public func willPresent(notification: UNNotification) -> UNNotificationPresentationOptions {
        [.banner, .list, .sound]
    }

    public func didReceive(response: UNNotificationResponse) {
        if let target = response.notification.request.content.userInfo["target"] as? String {
            WispSshPlugin.opened(target)
        }
    }
}
