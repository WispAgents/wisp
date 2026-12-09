// The phone's SSH computers at once, as Android's Reach.java: one tunnel per saved computer id, the plugin's connect calls
// waiting on it, and its state told to the page (`tunnel` events: connecting | ready | failed | idle, with the line).
import Foundation

/// What the page reaches a computer with: http://127.0.0.1:<port> and `Authorization: Bearer <token>`.
public struct Reached: Equatable {
    public let port: Int
    public let token: String
    public let name: String
    public let peer: String

    public var dictionary: [String: Any] {
        var o: [String: Any] = ["kind": "ssh", "port": port, "token": token, "name": name]
        if !peer.isEmpty { o["peer"] = peer }
        return o
    }
}

public final class Reach: @unchecked Sendable {
    public typealias Answer = (Result<Reached, Failure>) -> Void
    public struct Failure: Error, Equatable {
        public let message: String
        public init(message: String) {
            self.message = message
        }
    }

    private let lock = NSLock()
    private var tunnels: [String: Tunnel] = [:]
    private var waiting: [String: [Answer]] = [:]
    private let events: (_ id: String, _ state: String, _ line: String) -> Void

    public init(events: @escaping (_ id: String, _ state: String, _ line: String) -> Void) {
        self.events = events
    }

    private func locked<T>(_ f: () -> T) -> T {
        lock.lock()
        defer { lock.unlock() }
        return f()
    }

    /// The fingerprint the last connect to `id` refused, for *Trust the new key*.
    public func refusedKey(_ id: String) -> String? {
        locked { tunnels[id]?.refusedKey }
    }

    /// The computers with a tunnel now (connecting, up, or failed and not yet retried), and their states.
    public var states: [String: String] {
        locked { tunnels.compactMapValues { $0.state == "failed" ? nil : $0.state } }
    }

    /// Opens (or reuses) the tunnel to `id` and answers once it is up, or why it failed. `make` builds a fresh tunnel
    /// whose lines come back through `line(id:name:tunnel:text:)`.
    public func connect(id: String, name: String, hasPassword: Bool, make: () -> Tunnel, answer: @escaping Answer) {
        var start: Tunnel?
        var ready: Tunnel?
        lock.lock()
        var t = tunnels[id]
        if let old = t, old.state == "failed" {
            old.stop()
            t = nil
            tunnels[id] = nil
        }
        if let old = t, hasPassword, old.state != "ready" {
            // the password the page just asked for: an attempt still connecting without it would refuse the key again
            // and take this call with it; the new one settles every call waiting
            old.stop()
            t = nil
            tunnels[id] = nil
        }
        if let old = t, old.state == "ready" {
            ready = old
        } else {
            waiting[id, default: []].append(answer)
            if t == nil {
                let fresh = make()
                tunnels[id] = fresh
                start = fresh
            }
        }
        lock.unlock()
        if let ready { return answer(.success(Self.reached(ready, name))) }
        start?.start()
    }

    static func reached(_ t: Tunnel, _ name: String) -> Reached {
        Reached(port: t.localPort, token: t.token, name: name, peer: t.peer)
    }

    /// The tunnel's lines, in order: settles the waiting calls and tells the page its state.
    public func line(id: String, name: String, tunnel t: Tunnel, text: String) {
        var state: String?
        if text.hasPrefix("@@wisp open") {
            state = "ready"
        } else if text.hasPrefix("@@wisp fail ") {
            state = "failed"
        } else if text.hasPrefix("@@wisp lost ") || text.hasPrefix("@@wisp step ") {
            state = "connecting"
        }
        let settle: [Answer]? = locked {
            guard tunnels[id] === t else { return nil } // replaced or stopped meanwhile
            if state == "ready" || state == "failed" { return waiting.removeValue(forKey: id) ?? [] }
            return []
        }
        guard let settle else { return }
        for a in settle {
            if state == "ready" {
                a(.success(Self.reached(t, name)))
            } else {
                a(.failure(Failure(message: Self.failure(text))))
            }
        }
        if let state { events(id, state, text) }
    }

    /// "@@wisp fail <stage> <message>" → the message.
    static func failure(_ line: String) -> String {
        let rest = line.dropFirst("@@wisp fail ".count)
        guard let sp = rest.firstIndex(of: " ") else { return String(rest) }
        return String(rest[rest.index(after: sp)...])
    }

    /// ADR-0199: the open tunnel to `id` forwards `port` there too; the port here.
    public func forward(id: String, port: Int) throws -> Int {
        guard let t = locked({ tunnels[id] }) else { throw Closed("Not connected to that computer.") }
        return try t.forwardPort(port)
    }

    public func disconnect(_ id: String) {
        let (t, settle) = locked { (tunnels.removeValue(forKey: id), waiting.removeValue(forKey: id)) }
        t?.stop()
        for a in settle ?? [] { a(.failure(Failure(message: "Disconnected."))) }
        if t != nil { events(id, "idle", "") }
    }

    public func stopAll() {
        for id in locked({ Array(tunnels.keys) }) { disconnect(id) }
    }

    /// The app is back in front: every tunnel retries or checks wisp now.
    public func nudgeAll() {
        for t in locked({ Array(tunnels.values) }) { t.nudge() }
    }

    /// The app's background time ran out: every connection closes until `nudgeAll`.
    public func holdAll() {
        for t in locked({ Array(tunnels.values) }) { t.hold() }
    }
}
