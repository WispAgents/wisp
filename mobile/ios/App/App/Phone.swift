import RuneView
import UIKit
import UserNotifications

// The line between wisp's native app (apps/native, linked as wisp_phone) and this phone's own side: the Keychain, SSH,
// notes and the code scanner. The app calls by a number and a name, with JSON; each call is answered by its number
// (apps/native/phone/src/lib.rs).

@_silgen_name("wisp_phone_host")
private func wispPhoneHost(_ said: @convention(c) (UInt64, UnsafePointer<CChar>?, UnsafePointer<CChar>?) -> Void)
@_silgen_name("wisp_phone_view")
private func wispPhoneView() -> UnsafeMutableRawPointer?
@_silgen_name("wisp_phone_answer")
private func wispPhoneAnswer(_ n: UInt64, _ fine: Bool, _ body: UnsafePointer<CChar>?)
@_silgen_name("wisp_phone_event")
private func wispPhoneEvent(_ name: UnsafePointer<CChar>?, _ body: UnsafePointer<CChar>?)

@_silgen_name("wisp_phone_sound")
func wispPhoneSound(_ rate: UInt32, _ part: UnsafePointer<Float>?, _ len: Int)
@_silgen_name("wisp_phone_speak")
func wispPhoneSpeak(_ rate: UInt32, _ out: UnsafeMutablePointer<Float>?, _ len: Int) -> Bool

private func json(_ v: [String: Any]) -> String {
    guard JSONSerialization.isValidJSONObject(v), let d = try? JSONSerialization.data(withJSONObject: v) else { return "{}" }
    return String(data: d, encoding: .utf8) ?? "{}"
}

/// One call from the app. Answered once; a second answer finds nobody waiting.
public final class PhoneCall: NSObject {
    private let n: UInt64
    private let args: [String: Any]

    init(_ n: UInt64, _ args: [String: Any]) {
        self.n = n
        self.args = args
    }

    func getString(_ k: String) -> String? { args[k] as? String }
    func getInt(_ k: String) -> Int? { (args[k] as? NSNumber)?.intValue }
    func getBool(_ k: String) -> Bool? { (args[k] as? NSNumber)?.boolValue }
    func getObject(_ k: String) -> [String: Any]? { args[k] as? [String: Any] }
    func getArray(_ k: String) -> [Any]? { args[k] as? [Any] }
    func resolve(_ v: [String: Any] = [:]) { wispPhoneAnswer(n, true, json(v)) }
    func reject(_ why: String) { wispPhoneAnswer(n, false, why) }
}

/// A part of the phone's side, and the calls it takes: each is a method `name(_ call: PhoneCall)`.
public class PhonePart: NSObject {
    var calls: [String] { [] }
    /// once, when the app starts
    func load() {}

    final func tell(_ event: String, _ v: [String: Any]) { wispPhoneEvent(event, json(v)) }

    fileprivate final func take(_ name: String, _ call: PhoneCall) -> Bool {
        guard calls.contains(name) else { return false }
        perform(NSSelectorFromString(name + ":"), with: call)
        return true
    }
}

/// Every part, and the screen a sheet opens over.
final class Phone: NSObject, UNUserNotificationCenterDelegate, UIGestureRecognizerDelegate {
    static let shared = Phone()
    let ssh = WispSshPlugin()
    let notes = NotificationsPlugin()
    private lazy var parts: [PhonePart] = [ssh, notes, CodeScanner(), Capture()]
    private(set) var screen: UIViewController?

    /// The app's one screen, made at its scene's start.
    @MainActor func start() -> UIViewController {
        if let screen { return screen }
        UNUserNotificationCenter.current().delegate = self
        parts.forEach { $0.load() }
        wispPhoneHost { n, name, args in
            let name = name.map { String(cString: $0) } ?? ""
            let args = args.map { Data(String(cString: $0).utf8) }
            let v = args.flatMap { try? JSONSerialization.jsonObject(with: $0) } as? [String: Any]
            let call = PhoneCall(n, v ?? [:])
            if !Phone.shared.parts.contains(where: { $0.take(name, call) }) { call.reject("This phone can’t do that yet.") }
        }
        let vc = RuneViewController(factory: { wispPhoneView() })
        vc.view.backgroundColor = .systemBackground // under the first frame, light or dark
        // the way back, as in every app here: the page itself hears no edge
        let edge = UIScreenEdgePanGestureRecognizer(target: self, action: #selector(swiped))
        edge.edges = .left
        edge.delegate = self
        vc.view.addGestureRecognizer(edge)
        let away = UISwipeGestureRecognizer(target: self, action: #selector(sweptAway))
        away.direction = .left
        away.cancelsTouchesInView = false
        away.delegate = self
        vc.view.addGestureRecognizer(away)
        screen = vc
        return vc
    }

    @objc private func swiped(_ g: UIScreenEdgePanGestureRecognizer) {
        guard g.state == .ended, let v = g.view else { return }
        let far = g.translation(in: v).x, fast = g.velocity(in: v).x
        if far > v.bounds.width * 0.3 || (far > 24 && fast > 300) { ssh.tell("back", [:]) }
    }

    /// To the left: the list goes back where it came from, if it's out.
    @objc private func sweptAway() { ssh.tell("away", [:]) }

    func gestureRecognizer(_ g: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { g is UISwipeGestureRecognizer }

    // One the phone made itself or one pushed: with the app in front it's in the page already
    func userNotificationCenter(_ c: UNUserNotificationCenter, willPresent n: UNNotification, withCompletionHandler done: @escaping (UNNotificationPresentationOptions) -> Void) {
        done(notes.handler(n).willPresent(notification: n))
    }

    func userNotificationCenter(_ c: UNUserNotificationCenter, didReceive r: UNNotificationResponse, withCompletionHandler done: @escaping () -> Void) {
        notes.handler(r.notification).didReceive(response: r)
        done()
    }
}

/// Who shows a note, and hears it pressed.
protocol NoteHandler: AnyObject {
    func willPresent(notification: UNNotification) -> UNNotificationPresentationOptions
    func didReceive(response: UNNotificationResponse)
}
