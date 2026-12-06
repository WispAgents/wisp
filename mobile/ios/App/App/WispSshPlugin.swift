import Capacitor
import Foundation
import Security
import UIKit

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
        CAPPluginMethod(name: "trustHostKey", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "setStayConnected", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "getStayConnected", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "leave", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "secureGet", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "secureSet", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "secureRemove", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "openExternal", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "share", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "watchTasks", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "pushToken", returnType: CAPPluginReturnPromise),
    ]

    private static let listKey = "wisp.computers"
    private static let stayKey = "wisp.stay"
    private static let tokenPrefix = "token/"
    private static let neverKept = ["token", "password"]
    private let lock = NSLock()

    // MARK: tasks still to be heard from (ADR-0178)

    /// {title, text}: the page's words for the open computer's running / asking tasks ('' when none is left). Android
    /// shows them in its foreground service; here they hold background time while the app is behind (TaskWatch).
    @objc func watchTasks(_ call: CAPPluginCall) {
        TaskWatch.shared.set(call.getString("title") ?? "")
        call.resolve()
    }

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

    @objc func trustHostKey(_ call: CAPPluginCall) {
        call.reject("The iPhone app has no SSH computers yet.")
    }

    // Settings → Phone → Stay connected: kept for the page; iOS has no foreground service to start.
    @objc func setStayConnected(_ call: CAPPluginCall) {
        UserDefaults.standard.set(call.getBool("on") ?? false, forKey: Self.stayKey)
        call.resolve(["on": UserDefaults.standard.bool(forKey: Self.stayKey)])
    }

    @objc func getStayConnected(_ call: CAPPluginCall) {
        call.resolve(["on": UserDefaults.standard.bool(forKey: Self.stayKey)])
    }

    // Android's Back with nothing left to close sends the app behind; an iPhone app never leaves itself.
    @objc func leave(_ call: CAPPluginCall) {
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
