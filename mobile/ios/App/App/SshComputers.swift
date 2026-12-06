import CryptoKit
import Foundation
import WispTunnel

/// The iPhone's SSH computers (ADR-0179), as Android's Reach.java + Keys.java + HostTrust's store: one Ed25519 key per
/// phone in the Keychain (`sshkey/default`, its 32 raw bytes as base64), the host keys seen per `host:port` in
/// UserDefaults (not secret), wisp's bootstrap script from the bundle (the Xcode build phase fills its version), and
/// one tunnel per saved computer (`Reach`). The plugin keeps the computers list; this only reaches them.
final class SshComputers {
    static let shared = SshComputers()

    /// `tunnel` events for the page: {id, state, line}.
    var onTunnel: ((_ id: String, _ state: String, _ line: String) -> Void)?
    private(set) lazy var reach = Reach { [weak self] id, state, line in self?.onTunnel?(id, state, line) }
    let known: KnownHosts = DefaultsKnownHosts()
    private let lock = NSLock()
    private var cachedKey: Curve25519.Signing.PrivateKey?
    private var cachedTemplate: String?

    private static let keyName = "sshkey/default"

    /// The phone's key, made on first use (never leaves the Keychain but as its public line).
    func key() throws -> Curve25519.Signing.PrivateKey {
        lock.lock()
        defer { lock.unlock() }
        if let cachedKey { return cachedKey }
        if let b64 = Keychain.get(Self.keyName), let raw = Data(base64Encoded: b64), let k = try? SshKey.load(raw: raw) {
            cachedKey = k
            return k
        }
        let k = SshKey.generate()
        try Keychain.set(Self.keyName, k.rawRepresentation.base64EncodedString())
        cachedKey = k
        return k
    }

    /// `ssh-ed25519 AAAA… wisp-phone`, for *Copy this phone's key*, and its fingerprint.
    func publicKey() throws -> (line: String, fingerprint: String) {
        let line = try SshKey.authorizedKey(key())
        return (line, SshKey.fingerprint(openSSH: line))
    }

    private func template() throws -> String {
        lock.lock()
        defer { lock.unlock() }
        if let cachedTemplate { return cachedTemplate }
        guard let url = Bundle.main.url(forResource: "bootstrap", withExtension: "sh") else {
            throw Failure("This build of the app has no bootstrap script.")
        }
        let s = try String(contentsOf: url, encoding: .utf8)
        cachedTemplate = s
        return s
    }

    struct Failure: LocalizedError {
        let message: String
        init(_ m: String) { message = m }
        var errorDescription: String? { message }
    }

    /// Where a saved SSH computer is.
    static func target(_ c: [String: Any]) -> Bootstrap.Target {
        Bootstrap.target(c["target"] as? String ?? "", defaultPort: (c["sshPort"] as? Int) ?? 22)
    }

    /// Opens (or reuses) the tunnel to saved computer `c`: answers Reached, or why it can't.
    func connect(id: String, name: String, computer c: [String: Any], password: String?, answer: @escaping Reach.Answer) {
        let t = Self.target(c)
        guard !t.user.isEmpty, !t.host.isEmpty else { return answer(.failure(.init(message: "Add your user name: you@its-name"))) }
        let port = (c["port"] as? Int) ?? 4477
        let key: Curve25519.Signing.PrivateKey
        let script: String
        do {
            key = try self.key()
            script = Bootstrap.fill(try template(), port: port, command: c["command"] as? String ?? "")
        } catch {
            return answer(.failure(.init(message: error.localizedDescription)))
        }
        let trust = HostTrust(known: known, pinned: c["fingerprint"] as? String)
        let reach = self.reach
        let pw = (password ?? "").isEmpty ? nil : password
        reach.connect(id: id, name: name, hasPassword: pw != nil, make: {
            var box: Tunnel?
            let tunnel = Tunnel(host: t.host, sshPort: t.sshPort, user: t.user, password: pw, port: port, script: script, key: key, hostKeys: trust) { text in
                if let box { reach.line(id: id, name: name, tunnel: box, text: text) }
            }
            box = tunnel
            return tunnel
        }, answer: answer)
    }

    /// *Trust the new key*: only the fingerprint the last refusal showed.
    func trust(id: String, computer c: [String: Any], fingerprint: String) -> Bool {
        let t = Self.target(c)
        return HostTrust.trustNew(known, hostPort: HostTrust.hostPort(t.host, t.sshPort), fingerprint: fingerprint, shown: reach.refusedKey(id))
    }
}

/// The host keys the phone has seen, `host:port` → `SHA256:…` (public, so UserDefaults).
final class DefaultsKnownHosts: KnownHosts {
    private static let key = "wisp.hosts"
    private let lock = NSLock()

    func get(_ hostPort: String) -> String? {
        lock.lock()
        defer { lock.unlock() }
        return (UserDefaults.standard.dictionary(forKey: Self.key) as? [String: String])?[hostPort]
    }

    func put(_ hostPort: String, _ fingerprint: String) {
        lock.lock()
        defer { lock.unlock() }
        var all = (UserDefaults.standard.dictionary(forKey: Self.key) as? [String: String]) ?? [:]
        all[hostPort] = fingerprint
        UserDefaults.standard.set(all, forKey: Self.key)
    }
}
