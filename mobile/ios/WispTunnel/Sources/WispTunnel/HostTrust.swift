// Whose host key a connect accepts (ADR-0065 §2, ADR-0179 §1.3), as Android's HostTrust.java. A fingerprint pinned from
// the desktop's QR code (`wisp+ssh://…?fp=SHA256:…`) is the only key accepted, from the first connect on. Typed by hand,
// the first key is shown and kept (trust on first use). Another key than the kept one is refused. Either refusal happens
// in the key exchange, before any password or key is sent; the page offers *Trust the new key* behind a confirmation.
import Foundation

/// The fingerprints kept per `host:port` (not secret: UserDefaults in the app).
public protocol KnownHosts: AnyObject {
    func get(_ hostPort: String) -> String?
    func put(_ hostPort: String, _ fingerprint: String)
}

public final class MemoryKnownHosts: KnownHosts {
    private var map: [String: String] = [:]
    private let lock = NSLock()
    public init() {}
    public func get(_ hostPort: String) -> String? {
        lock.lock()
        defer { lock.unlock() }
        return map[hostPort]
    }

    public func put(_ hostPort: String, _ fingerprint: String) {
        lock.lock()
        defer { lock.unlock() }
        map[hostPort] = fingerprint
    }
}

/// Whether to accept a host key: nil to go on, else why not.
public protocol HostKeys {
    func refuse(host: String, port: Int, fingerprint: String) -> String?
}

public struct HostTrust: HostKeys {
    // The page reads these two exactly (mobile/web/src/bridge.ts hostKeyRefused).
    public static let changed = "This computer’s key changed: it is now "
    public static let notPinned = "This computer’s key isn’t the one its QR code showed: it is now "

    private let known: KnownHosts
    private let pinned: String?

    public init(known: KnownHosts, pinned: String?) {
        self.known = known
        self.pinned = (pinned ?? "").isEmpty ? nil : pinned
    }

    public static func hostPort(_ host: String, _ port: Int) -> String {
        "\(host):\(port)"
    }

    public func refuse(host: String, port: Int, fingerprint: String) -> String? {
        let id = Self.hostPort(host, port)
        if let pinned {
            if pinned != fingerprint { return Self.notPinned + fingerprint + "." }
            if known.get(id) != fingerprint { known.put(id, fingerprint) }
            return nil
        }
        guard let kept = known.get(id) else {
            known.put(id, fingerprint)
            return nil
        }
        return kept == fingerprint ? nil : Self.changed + fingerprint + "."
    }

    /// *Trust the new key*: keeps `fingerprint` only when it is the one the refusal showed (`shown`), so a confirmation
    /// for an older refusal can't trust whatever the computer shows next.
    public static func trustNew(_ known: KnownHosts, hostPort: String, fingerprint: String, shown: String?) -> Bool {
        guard !fingerprint.isEmpty, fingerprint == shown else { return false }
        known.put(hostPort, fingerprint)
        return true
    }
}
