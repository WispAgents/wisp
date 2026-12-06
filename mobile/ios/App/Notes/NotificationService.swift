import UserNotifications

/// The Notification Service Extension (ADR-0180): a pushed note arrives sealed (`{sealed, collapse}`, the grid's relay
/// saw only ciphertext) with a fallback text; this opens it with the phone's key (PushSeal, the Keychain group it
/// shares with the app) and shows what wisp said: the task's title and its words. The note's target goes along, so
/// a tap opens the task. One it can't open (not for this key, out of time) shows the fallback.
final class NotificationService: UNNotificationServiceExtension {
    private var handler: ((UNNotificationContent) -> Void)?
    private var shown: UNMutableNotificationContent?

    override func didReceive(_ request: UNNotificationRequest, withContentHandler contentHandler: @escaping (UNNotificationContent) -> Void) {
        handler = contentHandler
        guard let content = request.content.mutableCopy() as? UNMutableNotificationContent else { return contentHandler(request.content) }
        shown = content
        let info = request.content.userInfo
        if let sealed = info["sealed"] as? String, let collapse = info["collapse"] as? String {
            content.threadIdentifier = collapse // one thread per task, as the app's own notes
            if let note = PushSeal.open(sealed, collapse: collapse) {
                let title = (note["title"] as? String) ?? ""
                content.title = title.isEmpty ? "wisp" : title
                content.body = (note["body"] as? String) ?? ""
                var extra = content.userInfo
                extra["sealed"] = nil // opened: the tap needs only where it goes
                if let target = PushSeal.targetJSON(note) { extra[PushSeal.targetKey] = target }
                content.userInfo = extra
            }
        }
        contentHandler(content)
        handler = nil
    }

    override func serviceExtensionTimeWillExpire() {
        if let handler, let shown { handler(shown) }
        handler = nil
    }
}
