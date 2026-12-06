import Capacitor
import Foundation
import UIKit
import UserNotifications

/// The bundle's notifications on the iPhone (@wisp/shell's capacitorPlatform calls LocalNotifications.schedule), as
/// mobile/android/.../Notifications.java is Android's: same plugin name, methods and shapes, so the shell needs nothing
/// iOS-specific, and no @capacitor/local-notifications dependency. A note's identifier is its tag (the shell sends a
/// task's key), so a later note for the task replaces the earlier one and opening the task takes it away.
///
/// A tapped note hands its `extra` (a navigation Target, as JSON) to the page through WispSsh's `open` event, kept until
/// the page listens (a cold start), as Android's WispSshPlugin.opened does.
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

    static let targetKey = PushSeal.targetKey
    /// the router holds its handlers weakly
    private let pushed = PushNotes()

    override public func load() {
        // Capacitor's router is UNUserNotificationCenter's delegate; it hands local notes to this handler and pushed
        // ones (APNs, ADR-0180) to PushNotes
        bridge?.notificationRouter.localNotificationHandler = self
        pushed.bridge = bridge
        bridge?.notificationRouter.pushNotificationHandler = pushed
    }

    /// {notifications: [{id, title, body, extra}]}: posted now; `id` (a string or a number) is the note's identifier.
    @objc func schedule(_ call: CAPPluginCall) {
        let list = call.getArray("notifications", JSObject.self) ?? []
        let center = UNUserNotificationCenter.current()
        var ids: [JSObject] = []
        for (i, n) in list.enumerated() {
            // the task's bare id, as the relay's apns-collapse-id: this note and a pushed one for the task replace
            // each other, never show twice (ADR-0180)
            let tag = PushSeal.noteId(Self.tag(n["id"]) ?? String(i))
            let content = UNMutableNotificationContent()
            content.title = (n["title"] as? String) ?? "wisp"
            content.body = (n["body"] as? String) ?? ""
            content.sound = .default
            // one thread per task: iOS groups a task's notes together
            content.threadIdentifier = tag
            if let extra = Self.json(n["extra"]) { content.userInfo = [Self.targetKey: extra] }
            center.add(UNNotificationRequest(identifier: tag, content: content, trigger: nil))
            ids.append(["id": tag])
        }
        call.resolve(["notifications": ids])
    }

    /// {notifications: [{id}]}: those notes leave Notification Center (their task was opened in the app).
    @objc func removeDelivered(_ call: CAPPluginCall) {
        let list = call.getArray("notifications", JSObject.self) ?? []
        let tags = list.compactMap { Self.tag($0["id"]) }.map(PushSeal.noteId)
        if !tags.isEmpty { UNUserNotificationCenter.current().removeDeliveredNotifications(withIdentifiers: tags) }
        call.resolve()
    }

    @objc override public func checkPermissions(_ call: CAPPluginCall) {
        UNUserNotificationCenter.current().getNotificationSettings { s in
            call.resolve(["display": Self.display(s.authorizationStatus)])
        }
    }

    @objc override public func requestPermissions(_ call: CAPPluginCall) {
        UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge]) { _, _ in
            UNUserNotificationCenter.current().getNotificationSettings { s in
                call.resolve(["display": Self.display(s.authorizationStatus)])
            }
        }
    }

    // MARK: NotificationHandlerProtocol

    /// In front the page shows its own toast and posts no note; one that comes anyway (posted as the app came back) shows.
    public func willPresent(notification: UNNotification) -> UNNotificationPresentationOptions {
        [.banner, .list, .sound]
    }

    public func didReceive(response: UNNotificationResponse) {
        guard let target = response.notification.request.content.userInfo[Self.targetKey] as? String else { return }
        DispatchQueue.main.async { [weak self] in
            self?.bridge?.plugin(withName: "WispSsh")?.notifyListeners("open", data: ["target": target], retainUntilConsumed: true)
        }
    }

    // MARK: helpers

    private static func display(_ s: UNAuthorizationStatus) -> String {
        switch s {
        case .authorized, .provisional, .ephemeral: return "granted"
        case .denied: return "denied"
        default: return "prompt"
        }
    }

    private static func tag(_ v: Any?) -> String? {
        if let s = v as? String, !s.isEmpty { return s }
        if let n = v as? NSNumber { return n.stringValue }
        return nil
    }

    /// The Target as the page sent it, back to JSON for the `open` event (Android keeps it as a string too).
    private static func json(_ v: Any?) -> String? {
        guard let v, !(v is NSNull) else { return nil }
        if let s = v as? String { return s }
        guard JSONSerialization.isValidJSONObject(v), let d = try? JSONSerialization.data(withJSONObject: v) else { return nil }
        return String(data: d, encoding: .utf8)
    }
}

/// ADR-0178 on the iPhone: while a task on the open computer is still to be heard from (WispSsh.watchTasks), going
/// behind asks iOS for background time, so a note the page is posting as you leave still goes out. iOS has no
/// foreground service, and the time doesn't keep the page running: WebKit suspends the web view's process about 3 s
/// after Home whatever the app holds (IOS-15). A later note waits until the app comes back; push (APNs) would reach it.
final class TaskWatch {
    static let shared = TaskWatch()
    private var watching = false
    private var held: UIBackgroundTaskIdentifier = .invalid

    private init() {
        let nc = NotificationCenter.default
        nc.addObserver(forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main) { [weak self] _ in self?.behind() }
        nc.addObserver(forName: UIApplication.willEnterForegroundNotification, object: nil, queue: .main) { [weak self] _ in self?.release() }
    }

    /// '' when no task is left: the time held goes at once.
    func set(_ title: String) {
        DispatchQueue.main.async {
            self.watching = !title.isEmpty
            if !self.watching { self.release() }
            else if UIApplication.shared.applicationState == .background { self.behind() }
        }
    }

    private func behind() {
        guard watching, held == .invalid else { return }
        held = UIApplication.shared.beginBackgroundTask(withName: "wisp.watch") { [weak self] in self?.release() }
    }

    private func release() {
        guard held != .invalid else { return }
        UIApplication.shared.endBackgroundTask(held)
        held = .invalid
    }
}
