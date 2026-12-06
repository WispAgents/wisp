import Capacitor
import Foundation
import UIKit
import UserNotifications

extension Notification.Name {
    /// AppDelegate's didRegisterForRemoteNotificationsWithDeviceToken (object: the token's Data)
    static let wispApnsToken = Notification.Name("wisp.apns.token")
    /// AppDelegate's didFailToRegisterForRemoteNotificationsWithError (object: the Error)
    static let wispApnsFailed = Notification.Name("wisp.apns.failed")
}

/// This phone's APNs device token (ADR-0180), asked of iOS each time the page wants it (Apple's advice: it can change),
/// as hex: what the grid's relay takes. Answers within 15 seconds, else fails (no network): the page tries again on
/// its next resume, never waits for good.
final class ApnsToken {
    static let shared = ApnsToken()
    private var waiting: [(Result<String, Error>) -> Void] = []
    private var round = 0

    private init() {
        let nc = NotificationCenter.default
        nc.addObserver(forName: .wispApnsToken, object: nil, queue: .main) { [weak self] n in
            guard let d = n.object as? Data else { return }
            self?.answer(.success(d.map { String(format: "%02x", $0) }.joined()))
        }
        nc.addObserver(forName: .wispApnsFailed, object: nil, queue: .main) { [weak self] n in
            self?.answer(.failure((n.object as? Error) ?? Self.failed("iOS gave no notification token.")))
        }
    }

    func get(_ fn: @escaping (Result<String, Error>) -> Void) {
        DispatchQueue.main.async {
            self.waiting.append(fn)
            guard self.waiting.count == 1 else { return }
            self.round += 1
            let mine = self.round
            UIApplication.shared.registerForRemoteNotifications()
            DispatchQueue.main.asyncAfter(deadline: .now() + 15) { [weak self] in
                // only this round's wait: one answered already and a new one asked meanwhile isn't cut short
                guard let self, self.round == mine, !self.waiting.isEmpty else { return }
                self.answer(.failure(Self.failed("iOS gave no notification token in time.")))
            }
        }
    }

    private func answer(_ r: Result<String, Error>) {
        let all = waiting
        waiting = []
        for fn in all { fn(r) }
    }

    private static func failed(_ why: String) -> NSError {
        NSError(domain: "wisp.push", code: 1, userInfo: [NSLocalizedDescriptionKey: why])
    }
}

/// Pushed notes (Capacitor's router hands remote notifications here; local ones go to NotificationsPlugin). With the
/// app in front the page already says it (its toast, ADR-0017), so a pushed note goes to Notification Center
/// without a banner or a sound. A tapped one opens its task: the extension put its target in the note; if it couldn't
/// open it in time, the app opens the sealed note itself.
final class PushNotes: NSObject, NotificationHandlerProtocol {
    weak var bridge: CAPBridgeProtocol?

    func willPresent(notification: UNNotification) -> UNNotificationPresentationOptions {
        [.list]
    }

    func didReceive(response: UNNotificationResponse) {
        let info = response.notification.request.content.userInfo
        var target = info[PushSeal.targetKey] as? String
        if target == nil, #available(iOS 17, *), let sealed = info["sealed"] as? String, let collapse = info["collapse"] as? String,
           let note = PushSeal.open(sealed, collapse: collapse) {
            target = PushSeal.targetJSON(note)
        }
        guard let target else { return }
        DispatchQueue.main.async { [weak self] in
            self?.bridge?.plugin(withName: "WispSsh")?.notifyListeners("open", data: ["target": target], retainUntilConsumed: true)
        }
    }
}

extension WispSshPlugin {
    /// The page's push.ts asks for what the relay and `push.pair` need, without ever asking for notifications itself
    /// (the first task you start does): `{token, publicKey}` once they're allowed, else `{state: 'prompt' | 'denied'
    /// | 'unsupported'}`. iOS 17 has the HPKE that opens a note. The simulator answers without a token: its tokens are
    /// APNs' sandbox's, which the grid's production relay can't reach, so it never pairs a computer it can't notify.
    @objc func pushToken(_ call: CAPPluginCall) {
        guard #available(iOS 17, *) else { return call.resolve(["state": "unsupported"]) }
        UNUserNotificationCenter.current().getNotificationSettings { s in
            switch s.authorizationStatus {
            case .authorized, .provisional, .ephemeral: break
            case .denied: return call.resolve(["state": "denied"])
            default: return call.resolve(["state": "prompt"])
            }
            let key: String
            do {
                key = try PushSeal.publicKey()
            } catch {
                return call.reject(error.localizedDescription)
            }
            #if targetEnvironment(simulator)
            // for `xcrun simctl push` tests: the key a note must be sealed to, in the app's own container
            if let dir = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first {
                try? key.write(to: dir.appendingPathComponent("push-public-key.txt"), atomically: true, encoding: .utf8)
            }
            return call.resolve(["state": "simulator", "publicKey": key])
            #else
            ApnsToken.shared.get { r in
                switch r {
                case .success(let token): call.resolve(["token": token, "publicKey": key])
                case .failure(let e): call.reject(e.localizedDescription)
                }
            }
            #endif
        }
    }
}
