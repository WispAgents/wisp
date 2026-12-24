// One SSH computer, as Android's Tunnel.java (ADR-0179): SSH in with this phone's key (or the password once), run wisp's
// bootstrap script on `sh -s`, and once it says `@@wisp ready`, forward 127.0.0.1:<local> here to 127.0.0.1:<port> there.
// Progress goes out as the script's `@@wisp …` lines plus a few of our own, which the page reads (mobile/web/src/bridge.ts:
// the failure words below are matched there). A connection that drops after it was up is retried; a failure before that
// waits for the user. `hold()` closes it while the app is in the background, `nudge()` brings it back at once.
import Crypto
import Foundation
import NIOCore
import NIOPosix
import NIOSSH

public final class Tunnel: @unchecked Sendable {
    public typealias Lines = (String) -> Void

    static let retryMs: [Int] = [2_000, 5_000, 15_000, 30_000, 60_000]
    // While up, wisp is asked through the tunnel this often: SSH can stay up after wisp stopped there.
    static var watchMs = 15_000
    static let watchMisses = 2
    static var watchTimeoutMs = 5_000
    static let wispDownLine = "wisp stopped on that computer. Starting it again…"
    static let heldLine = "Paused while wisp is in the background."
    /// The shell command that adds this phone's key there once (desktop's letin, Android's ADD_KEY).
    static let addKey = "sh -c 'umask 077; mkdir -p ~/.ssh && touch ~/.ssh/authorized_keys && read -r k && { grep -qxF \"$k\" ~/.ssh/authorized_keys || printf \"%s\\n\" \"$k\" >> ~/.ssh/authorized_keys; }'"
    static let readServerJson = "sh -c 'cat \"${WISP_HOME:-$HOME/.wisp}/server.json\" 2>/dev/null'"

    public let host: String
    public let user: String
    public let script: String
    public let sshPort: Int
    public let port: Int
    private let key: Curve25519.Signing.PrivateKey
    private let hostKeys: HostKeys
    private let out: Lines
    /// Where the phone end listens (tests use another loopback address when wisp runs on the same Mac).
    public var bindHost = "127.0.0.1"
    /// Several computers at once: the phone end takes another port when `port` is taken here.
    public var anyLocalPort = true

    private static let group = MultiThreadedEventLoopGroup(numberOfThreads: 2)

    private let lock = NSLock()
    private let wake = NSCondition()
    private var _state = "connecting" // connecting | ready | failed | idle
    private var _password: String?
    private var stopped = false
    private var held = false
    private var ssh: Channel?
    private var server: Channel?
    private var stage = "ssh"
    private var refusal: String?
    private var _rejectedKey: String?
    private var everUp = false
    private var tries = 0
    private var wispDown = false
    private var _localPort = 0
    private var _token = ""
    private var _peer = ""
    private var lines: [String] = []
    // ADR-0199: the computer's other ports this session forwards too, by their port there (forwardPort)
    private var extra: [Int: Channel] = [:]
    private var extraOf: Channel?
    private let extraLock = NSLock()

    public init(host: String, sshPort: Int, user: String, password: String?, port: Int, script: String, key: Curve25519.Signing.PrivateKey, hostKeys: HostKeys, out: @escaping Lines) {
        self.host = host
        self.sshPort = sshPort
        self.user = user
        _password = (password ?? "").isEmpty ? nil : password
        self.port = port
        self.script = script
        self.key = key
        self.hostKeys = hostKeys
        self.out = out
    }

    private func locked<T>(_ f: () -> T) -> T {
        lock.lock()
        defer { lock.unlock() }
        return f()
    }

    public var state: String { locked { _state } }
    public var localPort: Int { locked { _localPort } }
    public var token: String { locked { _token } }
    public var peer: String { locked { _peer } }
    /// The host key fingerprint this connect refused, or nil.
    public var refusedKey: String? { locked { _rejectedKey } }
    /// Still holding the password: true only until the phone's key is added there.
    public var hasPassword: Bool { locked { _password != nil } }
    public var recentLines: [String] { locked { lines } }

    public func start() {
        let t = Thread { [weak self] in self?.loop() }
        t.name = "wisp-ssh"
        t.start()
    }

    public func stop() {
        locked {
            stopped = true
            _state = "idle"
        }
        close()
        wake.lock()
        wake.broadcast()
        wake.unlock()
    }

    /// The app went to the background: close the connection now; `nudge()` reconnects when it's back.
    public func hold() {
        let wasUp = locked { () -> Bool in
            if stopped { return false }
            held = true
            return ssh != nil
        }
        if wasUp { close() }
    }

    /// The app is back in front (or the page failed to load): retry now if waiting; if up, ask wisp and reconnect at once
    /// when it doesn't answer.
    public func nudge() {
        let go = locked { () -> Bool in
            if stopped { return false }
            tries = 0
            held = false
            return true
        }
        guard go else { return }
        wake.lock()
        wake.broadcast()
        wake.unlock()
        guard state == "ready" else { return }
        let c = locked { ssh }
        DispatchQueue.global().async { [self] in
            if (try? ping(timeoutMs: 3_000)) == nil, state == "ready", let c, locked({ ssh }) === c { drop(c) }
        }
    }

    private func emit(_ text: String) {
        let go = locked { () -> Bool in
            if stopped { return false }
            lines.append(text)
            if lines.count > 300 { lines.removeFirst() }
            return true
        }
        if go { out(text) }
    }

    private func setState(_ s: String) {
        locked { _state = s }
    }

    private var isStopped: Bool { locked { stopped } }

    private func loop() {
        while !isStopped {
            var lost: String
            do {
                if try !once() { return } // the script said why it can't go on
                lost = locked { wispDown } ? Self.wispDownLine : "Connection lost."
            } catch {
                if isStopped { return }
                let (up, refused) = locked { (everUp, refusal != nil) }
                // Before the first success, or when the computer refuses us: the user has to act.
                if !up || refused || error is AuthFailed {
                    setState("failed")
                    emit("@@wisp fail \(locked { stage }) \(message(error))")
                    return
                }
                lost = locked { wispDown } ? Self.wispDownLine : message(error)
            }
            if isStopped { return }
            if locked({ held }) { lost = Self.heldLine }
            setState("connecting")
            emit("@@wisp lost \(lost)")
            if locked({ () -> Bool in
                let d = wispDown
                wispDown = false
                return d
            }) { continue } // SSH itself is fine: run the script again now, it starts wisp
            wake.lock()
            if locked({ held }) {
                while locked({ held && !stopped }) { wake.wait() }
            } else {
                let i = locked { () -> Int in
                    let n = tries
                    tries += 1
                    return n
                }
                _ = wake.wait(until: Date().addingTimeInterval(Double(Self.retryMs[min(i, Self.retryMs.count - 1)]) / 1000))
            }
            wake.unlock()
        }
    }

    // MARK: one session

    /// One SSH session. False when the script failed (stop), true when it ended after being up.
    private func once() throws -> Bool {
        locked {
            stage = "ssh"
            _rejectedKey = nil
            refusal = nil
        }
        emit("@@wisp step ssh run " + (locked { everUp } ? "Reconnecting…" : "\(user)@\(host)"))
        let auth = Auth(user: user, key: key, password: locked { _password })
        let trust = Trust { [self] fp in
            guard let why = hostKeys.refuse(host: host, port: sshPort, fingerprint: fp) else { return nil }
            locked {
                refusal = why // in the key exchange: no password or key has been sent
                _rejectedKey = fp
            }
            return why
        }
        let ready = AuthWaiter()
        let c: Channel
        do {
            c = try ClientBootstrap(group: Self.group)
                .connectTimeout(.seconds(15))
                .channelOption(ChannelOptions.socketOption(.so_keepalive), value: 1)
                .channelInitializer { ch in
                    ch.eventLoop.makeCompletedFuture {
                        try ch.pipeline.syncOperations.addHandlers([
                            NIOSSHHandler(role: .client(.init(userAuthDelegate: auth, serverAuthDelegate: trust)), allocator: ch.allocator, inboundChildChannelInitializer: nil),
                            ready,
                        ])
                    }
                }
                .connect(host: host, port: sshPort).wait()
        }
        locked { ssh = c }
        defer { close() }
        do {
            try ready.done.futureResult.wait()
        } catch {
            if auth.keyboardInteractiveOnly { throw KeyboardInteractiveOnly() }
            if auth.exhausted { throw AuthFailed(withPassword: auth.password != nil) }
            throw error
        }
        if auth.usedPassword { letIn(c) }

        let queue = LineQueue()
        let session = try Session.open(on: c, command: "sh -s", onLine: { queue.put($0) }, onEnd: { queue.finish() })
        session.write(script) // stdin stays open: the script ends in `cat`, which holds the session
        while let line = queue.take() {
            guard line.hasPrefix("@@wisp ") else { continue }
            emit(line)
            if line.hasPrefix("@@wisp fail ") {
                setState("failed")
                return false
            }
            if line.hasPrefix("@@wisp ready") {
                if anyLocalPort { readServer(c) }
                try forward(c)
            }
        }
        if !locked({ everUp }) { throw Closed("The computer closed the session before wisp was ready.") }
        return true
    }

    // Signed in with the password: add this phone's key there once, so the next connect needs no password.
    private func letIn(_ c: Channel) {
        guard let s = try? Session.open(on: c, command: Self.addKey, onLine: nil, onEnd: nil) else { return }
        s.write(SshKey.authorizedKey(key) + "\n")
        s.closeInput()
        if s.wait(seconds: 15) == 0 {
            locked { _password = nil } // the key signs in from now on
            emit("@@wisp keyed")
        }
    }

    // The loopback token and peer id wisp there wrote to server.json (ADR-0171): the page sends the token as a Bearer
    // header (any app on the phone can reach the forwarded port, so Host alone is not enough).
    private func readServer(_ c: Channel) {
        guard let s = try? Session.open(on: c, command: Self.readServerJson, onLine: nil, onEnd: nil) else { return }
        s.closeInput()
        _ = s.wait(seconds: 10)
        let json = String(decoding: s.output, as: UTF8.self)
        locked {
            _token = Bootstrap.field(json, "token")
            _peer = Bootstrap.field(json, "peer")
        }
    }

    private func forward(_ c: Channel) throws {
        locked { stage = "tunnel" }
        emit("@@wisp step tunnel run")
        let bootstrap = listener(on: c, target: port)
        let s: Channel
        do {
            s = try bootstrap.bind(host: bindHost, port: port).wait()
        } catch {
            guard anyLocalPort else { throw Closed("Port \(port) is already in use on this phone.") }
            // another computer holds it: the one this had before it dropped (the app's page is at it), else any free one
            let had = localPort
            if had > 0, had != port, let again = try? bootstrap.bind(host: bindHost, port: had).wait() { s = again }
            else { s = try bootstrap.bind(host: bindHost, port: 0).wait() }
        }
        locked {
            server = s
            _localPort = s.localAddress?.port ?? 0
        }
        let version = try health()
        locked {
            everUp = true
            tries = 0
        }
        setState("ready")
        emit("@@wisp step tunnel done 127.0.0.1:\(localPort) → \(port)")
        emit("@@wisp open \(version)")
        watch(c)
    }

    /// Forwards `remote` there (a My Stuff app's port, ADR-0199) on this session too: the port it listens on here.
    /// The same port when it's free here, so the app keeps its origin (and so its storage) from one open to the next;
    /// another one otherwise. wisp's own port is the tunnel itself. A reconnect closes them; the next ask makes them
    /// again.
    public func forwardPort(_ remote: Int) throws -> Int {
        extraLock.lock()
        defer { extraLock.unlock() }
        guard let c = locked({ ssh }), state == "ready" else { throw Closed("Not connected to that computer yet.") }
        if remote == port { return localPort }
        if locked({ extraOf }) !== c {
            closeExtra()
            locked { extraOf = c }
        }
        if let open = locked({ extra[remote] }), open.isActive, let p = open.localAddress?.port { return p }
        let b = listener(on: c, target: remote)
        let s: Channel
        do {
            s = try b.bind(host: bindHost, port: remote).wait()
        } catch {
            s = try b.bind(host: bindHost, port: 0).wait() // something here holds it: any free port
        }
        locked { extra[remote] = s }
        return s.localAddress?.port ?? 0
    }

    private func closeExtra() {
        let all = locked { () -> [Channel] in
            let a = Array(extra.values)
            extra = [:]
            extraOf = nil
            return a
        }
        for s in all { s.close(promise: nil) }
    }

    /// A listener here whose every connection is a direct-tcpip channel to 127.0.0.1:`target` there.
    private func listener(on c: Channel, target: Int) -> ServerBootstrap {
        ServerBootstrap(group: c.eventLoop)
            .serverChannelOption(ChannelOptions.socketOption(.so_reuseaddr), value: 1)
            .childChannelOption(ChannelOptions.allowRemoteHalfClosure, value: true)
            .childChannelInitializer { inbound in
                let (ours, theirs) = GlueHandler.matchedPair()
                let made = inbound.eventLoop.makePromise(of: Channel.self)
                guard let from = inbound.remoteAddress,
                      let sshHandler = try? c.pipeline.syncOperations.handler(type: NIOSSHHandler.self) else {
                    return inbound.eventLoop.makeFailedFuture(Closed("The SSH connection is gone."))
                }
                sshHandler.createChannel(made, channelType: .directTCPIP(.init(targetHost: "127.0.0.1", targetPort: target, originatorAddress: from))) { child, _ in
                    child.eventLoop.makeCompletedFuture {
                        try child.pipeline.syncOperations.addHandlers([SSHWrapperHandler(), theirs])
                    }
                }
                return made.futureResult.flatMap { _ in inbound.pipeline.addHandler(ours) }
            }
    }

    // Asks wisp every watchMs while this session lasts; two misses in a row cut the session, and the loop runs the
    // script again, which starts wisp when it isn't running.
    private func watch(_ c: Channel) {
        let t = Thread { [weak self] in
            var misses = 0
            while let self {
                Thread.sleep(forTimeInterval: Double(Self.watchMs) / 1000)
                if self.isStopped || self.locked({ self.ssh }) !== c || self.state != "ready" { return }
                if (try? self.ping(timeoutMs: Self.watchTimeoutMs)) != nil {
                    misses = 0
                } else {
                    misses += 1
                    if misses >= Self.watchMisses {
                        self.drop(c)
                        return
                    }
                }
            }
        }
        t.name = "wisp-watch"
        t.start()
    }

    // wisp didn't answer through the tunnel. Is it the network or wisp? Ask sshd for a fresh channel to wisp's port:
    // refusing it means SSH is fine and nothing listens there, so wisp stopped and the loop runs the script again.
    private func drop(_ c: Channel) {
        let opened = c.eventLoop.makePromise(of: Channel.self)
        let target = port
        c.eventLoop.execute {
            do {
                let h = try c.pipeline.syncOperations.handler(type: NIOSSHHandler.self)
                let from = (try? SocketAddress(ipAddress: "127.0.0.1", port: 0)) ?? c.localAddress!
                h.createChannel(opened, channelType: .directTCPIP(.init(targetHost: "127.0.0.1", targetPort: target, originatorAddress: from))) { child, _ in
                    child.eventLoop.makeSucceededVoidFuture()
                }
            } catch {
                opened.fail(error)
            }
        }
        c.eventLoop.scheduleTask(in: .seconds(5)) { opened.fail(Closed("timed out")) }
        var gone = false
        do {
            let child = try opened.futureResult.wait()
            child.close(promise: nil) // it opens: wisp listens but didn't answer in time
        } catch let e as NIOSSHError where e.type == .channelSetupRejected {
            gone = true
        } catch {}
        locked { wispDown = gone }
        if locked({ ssh }) === c { close() }
    }

    // wisp's /api/health through the tunnel: the forward is only useful once wisp answers there.
    private func health() throws -> String {
        var last: Error?
        for _ in 0..<6 where !isStopped {
            do {
                return try ping(timeoutMs: 4_000)
            } catch {
                last = error
                Thread.sleep(forTimeInterval: 0.5)
            }
        }
        throw Closed("The tunnel opened, but wisp doesn’t answer through it." + (last.map { " (\($0.localizedDescription))" } ?? ""))
    }

    /// One /api/health through the tunnel: wisp's version.
    func ping(timeoutMs: Int) throws -> String {
        let at = localPort > 0 ? localPort : port
        let h = bindHost.contains(":") ? "[\(bindHost)]" : bindHost
        guard let url = URL(string: "http://\(h):\(at)/api/health") else { throw Closed("bad address") }
        var req = URLRequest(url: url, timeoutInterval: Double(timeoutMs) / 1000)
        let tok = token
        if !tok.isEmpty { req.setValue("Bearer \(tok)", forHTTPHeaderField: "Authorization") }
        let done = DispatchSemaphore(value: 0)
        var result: Result<String, Error> = .failure(Closed("no answer"))
        let task = Self.http.dataTask(with: req) { data, resp, err in
            if let err {
                result = .failure(err)
            } else if let r = resp as? HTTPURLResponse, (200..<300).contains(r.statusCode) {
                let o = data.flatMap { try? JSONSerialization.jsonObject(with: $0) as? [String: Any] }
                result = .success(o?["version"] as? String ?? "")
            } else {
                result = .failure(Closed("wisp answered \((resp as? HTTPURLResponse)?.statusCode ?? 0)"))
            }
            done.signal()
        }
        task.resume()
        if done.wait(timeout: .now() + .milliseconds(timeoutMs + 500)) == .timedOut {
            task.cancel()
            throw Closed("timed out")
        }
        return try result.get()
    }

    private static let http: URLSession = {
        let c = URLSessionConfiguration.ephemeral
        c.requestCachePolicy = .reloadIgnoringLocalCacheData
        c.waitsForConnectivity = false
        return URLSession(configuration: c)
    }()

    func close() {
        closeExtra()
        let (s, c) = locked { () -> (Channel?, Channel?) in
            let s = server
            let c = ssh
            server = nil
            ssh = nil
            return (s, c)
        }
        s?.close(promise: nil)
        c?.close(promise: nil)
    }

    // MARK: words the page reads (bridge.ts sshFailure)

    private func message(_ e: Error) -> String {
        if let why = locked({ refusal }) { return why }
        if e is KeyboardInteractiveOnly {
            return "This computer asks for its password in a way the iPhone app can’t answer yet. Add this phone’s key to ~/.ssh/authorized_keys there (Copy this phone’s key), then connect again."
        }
        if let a = e as? AuthFailed {
            return a.withPassword ? "Authentication failed: the machine refused this phone’s key and the password." : "Authentication failed: the machine refused this phone’s key."
        }
        if let c = e as? Closed { return c.message }
        if let ce = e as? NIOConnectionError {
            if ce.dnsAError != nil, ce.dnsAAAAError != nil, ce.connectionErrors.isEmpty { return "Couldn’t resolve \(host)." }
            if let first = ce.connectionErrors.first?.error { return message(first) }
        }
        if case ChannelError.connectTimeout = e { return "Timed out reaching \(host):\(sshPort)." }
        if let io = e as? IOError {
            switch io.errnoCode {
            case ECONNREFUSED: return "Connection refused by \(host):\(sshPort)."
            case ETIMEDOUT: return "Timed out reaching \(host):\(sshPort)."
            case EHOSTUNREACH, ENETUNREACH: return "\(host) is unreachable from this phone."
            default: break
            }
        }
        if e is NIOSSHError, !locked({ everUp }) {
            return "The SSH connection to \(host) failed (\(e))."
        }
        return "\(e)"
    }
}

// MARK: errors

struct AuthFailed: Error {
    let withPassword: Bool
}

struct KeyboardInteractiveOnly: Error {}

struct Closed: Error, LocalizedError {
    let message: String
    init(_ m: String) { message = m }
    var errorDescription: String? { message }
}

// MARK: sign-in

/// None (Tailscale SSH lets tailnet devices in by identity), then this phone's key, then the password once.
final class Auth: NIOSSHClientUserAuthenticationDelegate, @unchecked Sendable {
    let user: String
    let key: Curve25519.Signing.PrivateKey
    let password: String?
    private var tried: Set<String> = []
    private var last = ""
    private(set) var exhausted = false
    private(set) var keyboardInteractiveOnly = false

    init(user: String, key: Curve25519.Signing.PrivateKey, password: String?) {
        self.user = user
        self.key = key
        self.password = password
    }

    /// Signed in with the password (the last offer before success): the phone's key is added there.
    var usedPassword: Bool { last == "password" }

    func nextAuthenticationType(availableMethods: NIOSSHAvailableUserAuthenticationMethods, nextChallengePromise: EventLoopPromise<NIOSSHUserAuthenticationOffer?>) {
        func offer(_ name: String, _ o: NIOSSHUserAuthenticationOffer.Offer) {
            tried.insert(name)
            last = name
            nextChallengePromise.succeed(.init(username: user, serviceName: "ssh-connection", offer: o))
        }
        if !tried.contains("none") { return offer("none", .none) }
        if availableMethods.contains(.publicKey), !tried.contains("key") {
            return offer("key", .privateKey(.init(privateKey: NIOSSHPrivateKey(ed25519Key: key))))
        }
        if let password, !tried.contains("password") {
            if availableMethods.contains(.password) { return offer("password", .password(.init(password: password))) }
            // swift-nio-ssh has no keyboard-interactive: a server that only asks that way can't take the password
            keyboardInteractiveOnly = true
        }
        exhausted = true
        nextChallengePromise.fail(AuthFailed(withPassword: password != nil))
    }
}

/// The host key check, in the key exchange.
final class Trust: NIOSSHClientServerAuthenticationDelegate, @unchecked Sendable {
    let refuse: (String) -> String?
    init(_ refuse: @escaping (String) -> String?) { self.refuse = refuse }

    func validateHostKey(hostKey: NIOSSHPublicKey, validationCompletePromise: EventLoopPromise<Void>) {
        if let why = refuse(SshKey.fingerprint(hostKey)) {
            validationCompletePromise.fail(Closed(why))
        } else {
            validationCompletePromise.succeed(())
        }
    }
}

/// Succeeds once the server lets us in; fails with the first error or when the connection closes first.
final class AuthWaiter: ChannelInboundHandler, @unchecked Sendable {
    typealias InboundIn = Any
    private var promise: EventLoopPromise<Void>?
    private let made = DispatchSemaphore(value: 0)
    private var _done: EventLoopPromise<Void>!

    var done: EventLoopPromise<Void> {
        made.wait()
        made.signal()
        return _done
    }

    func handlerAdded(context: ChannelHandlerContext) {
        _done = context.eventLoop.makePromise()
        promise = _done
        made.signal()
    }

    func userInboundEventTriggered(context: ChannelHandlerContext, event: Any) {
        if event is UserAuthSuccessEvent {
            promise?.succeed(())
            promise = nil
        }
        context.fireUserInboundEventTriggered(event)
    }

    func errorCaught(context: ChannelHandlerContext, error: Error) {
        promise?.fail(error)
        promise = nil
        context.close(promise: nil)
    }

    func channelInactive(context: ChannelHandlerContext) {
        promise?.fail(Closed("The computer closed the connection."))
        promise = nil
        context.fireChannelInactive()
    }

    func handlerRemoved(context: ChannelHandlerContext) {
        promise?.fail(Closed("The computer closed the connection."))
        promise = nil
    }
}

// MARK: sessions (exec)

/// One `exec` on the connection: stdin written by us, stdout read as lines (and kept), the exit status.
final class Session: @unchecked Sendable {
    let channel: Channel
    private let handler: ExecHandler

    private init(channel: Channel, handler: ExecHandler) {
        self.channel = channel
        self.handler = handler
    }

    static func open(on c: Channel, command: String, onLine: ((String) -> Void)?, onEnd: (() -> Void)?) throws -> Session {
        let handler = ExecHandler(command: command, onLine: onLine, onEnd: onEnd)
        let made = c.eventLoop.makePromise(of: Channel.self)
        c.eventLoop.execute {
            do {
                let ssh = try c.pipeline.syncOperations.handler(type: NIOSSHHandler.self)
                ssh.createChannel(made, channelType: .session) { child, _ in
                    child.eventLoop.makeCompletedFuture { try child.pipeline.syncOperations.addHandler(handler) }
                }
            } catch {
                made.fail(error)
            }
        }
        let child = try made.futureResult.wait()
        try handler.started.futureResult.wait()
        return Session(channel: child, handler: handler)
    }

    func write(_ text: String) {
        var b = channel.allocator.buffer(capacity: text.utf8.count)
        b.writeString(text)
        channel.writeAndFlush(SSHChannelData(type: .channel, data: .byteBuffer(b)), promise: nil)
    }

    func closeInput() {
        channel.close(mode: .output, promise: nil)
    }

    /// The exit status, or nil (timed out, or none sent).
    func wait(seconds: Int64) -> Int? {
        channel.eventLoop.scheduleTask(in: .seconds(seconds)) { [channel] in channel.close(promise: nil) }
        _ = try? channel.closeFuture.wait()
        return handler.exitStatus
    }

    var output: Data { handler.output }
}

final class ExecHandler: ChannelInboundHandler, @unchecked Sendable {
    typealias InboundIn = SSHChannelData
    let command: String
    let onLine: ((String) -> Void)?
    let onEnd: (() -> Void)?
    var started: EventLoopPromise<Void>!
    private var startedDone = false
    private(set) var exitStatus: Int?
    private(set) var output = Data()
    private var partial = Data()

    init(command: String, onLine: ((String) -> Void)?, onEnd: (() -> Void)?) {
        self.command = command
        self.onLine = onLine
        self.onEnd = onEnd
    }

    func handlerAdded(context: ChannelHandlerContext) {
        started = context.eventLoop.makePromise()
        context.channel.setOption(ChannelOptions.allowRemoteHalfClosure, value: true).whenFailure { [weak self] e in self?.settle(e) }
    }

    /// `started` once: the exec answered, or why not (also when the channel goes first).
    private func settle(_ e: Error?) {
        guard !startedDone, let started else { return }
        startedDone = true
        if let e { started.fail(e) } else { started.succeed(()) }
    }

    func handlerRemoved(context: ChannelHandlerContext) {
        settle(Closed("The session closed."))
    }

    func channelActive(context: ChannelHandlerContext) {
        let p = context.eventLoop.makePromise(of: Void.self)
        context.triggerUserOutboundEvent(SSHChannelRequestEvent.ExecRequest(command: command, wantReply: true), promise: p)
        p.futureResult.whenComplete { [weak self] r in
            switch r {
            case .success: self?.settle(nil)
            case .failure(let e): self?.settle(e)
            }
        }
        context.fireChannelActive()
    }

    func channelRead(context: ChannelHandlerContext, data: NIOAny) {
        let d = unwrapInboundIn(data)
        guard case .channel = d.type, case .byteBuffer(let b) = d.data else { return } // stderr: not read
        let bytes = Data(b.readableBytesView)
        output.append(bytes)
        guard let onLine else { return }
        partial.append(bytes)
        while let nl = partial.firstIndex(of: 0x0A) {
            let line = partial[partial.startIndex..<nl]
            partial = Data(partial[partial.index(after: nl)...])
            onLine(String(decoding: line, as: UTF8.self).trimmingCharacters(in: CharacterSet(charactersIn: "\r")))
        }
    }

    func userInboundEventTriggered(context: ChannelHandlerContext, event: Any) {
        if let s = event as? SSHChannelRequestEvent.ExitStatus { exitStatus = s.exitStatus }
        context.fireUserInboundEventTriggered(event)
    }

    func channelInactive(context: ChannelHandlerContext) {
        if !partial.isEmpty, let onLine { onLine(String(decoding: partial, as: UTF8.self)) }
        partial = Data()
        settle(Closed("The session closed."))
        onEnd?()
        context.fireChannelInactive()
    }

    func errorCaught(context: ChannelHandlerContext, error: Error) {
        context.close(promise: nil)
    }
}

/// Lines from the event loop to the tunnel's thread, which may block on them.
final class LineQueue: @unchecked Sendable {
    private var items: [String] = []
    private var ended = false
    private let cond = NSCondition()

    func put(_ s: String) {
        cond.lock()
        items.append(s)
        cond.signal()
        cond.unlock()
    }

    func finish() {
        cond.lock()
        ended = true
        cond.broadcast()
        cond.unlock()
    }

    func take() -> String? {
        cond.lock()
        defer { cond.unlock() }
        while items.isEmpty && !ended { cond.wait() }
        return items.isEmpty ? nil : items.removeFirst()
    }
}

// MARK: forwarding (swift-nio-ssh's NIOSSHClient example, Apache-2.0)

/// SSH channel data ↔ plain bytes, for the forwarded side.
final class SSHWrapperHandler: ChannelDuplexHandler {
    typealias InboundIn = SSHChannelData
    typealias InboundOut = ByteBuffer
    typealias OutboundIn = ByteBuffer
    typealias OutboundOut = SSHChannelData

    func channelRead(context: ChannelHandlerContext, data: NIOAny) {
        let d = unwrapInboundIn(data)
        guard case .channel = d.type, case .byteBuffer(let b) = d.data else { return }
        context.fireChannelRead(wrapInboundOut(b))
    }

    func write(context: ChannelHandlerContext, data: NIOAny, promise: EventLoopPromise<Void>?) {
        context.write(wrapOutboundOut(SSHChannelData(type: .channel, data: .byteBuffer(unwrapOutboundIn(data)))), promise: promise)
    }
}

/// Two channels glued: what one reads, the other writes, with back-pressure and half-close passed through.
final class GlueHandler {
    private var partner: GlueHandler?
    private var context: ChannelHandlerContext?
    private var pendingRead = false

    private init() {}

    static func matchedPair() -> (GlueHandler, GlueHandler) {
        let a = GlueHandler()
        let b = GlueHandler()
        a.partner = b
        b.partner = a
        return (a, b)
    }

    private func partnerWrite(_ data: NIOAny) { context?.write(data, promise: nil) }
    private func partnerFlush() { context?.flush() }
    private func partnerWriteEOF() { context?.close(mode: .output, promise: nil) }
    private func partnerCloseFull() { context?.close(promise: nil) }
    private func partnerBecameWritable() {
        if pendingRead {
            pendingRead = false
            context?.read()
        }
    }

    private var partnerWritable: Bool { context?.channel.isWritable ?? false }
}

extension GlueHandler: ChannelDuplexHandler {
    typealias InboundIn = NIOAny
    typealias OutboundIn = NIOAny
    typealias OutboundOut = NIOAny

    func handlerAdded(context: ChannelHandlerContext) {
        self.context = context
        if context.channel.isWritable { partner?.partnerBecameWritable() }
    }

    func handlerRemoved(context: ChannelHandlerContext) {
        self.context = nil
        partner = nil
    }

    func channelRead(context: ChannelHandlerContext, data: NIOAny) { partner?.partnerWrite(data) }
    func channelReadComplete(context: ChannelHandlerContext) { partner?.partnerFlush() }
    func channelInactive(context: ChannelHandlerContext) { partner?.partnerCloseFull() }

    func userInboundEventTriggered(context: ChannelHandlerContext, event: Any) {
        if let e = event as? ChannelEvent, case .inputClosed = e { partner?.partnerWriteEOF() }
    }

    func errorCaught(context: ChannelHandlerContext, error: Error) { partner?.partnerCloseFull() }

    func channelWritabilityChanged(context: ChannelHandlerContext) {
        if context.channel.isWritable { partner?.partnerBecameWritable() }
    }

    func read(context: ChannelHandlerContext) {
        if let partner, partner.partnerWritable {
            context.read()
        } else {
            pendingRead = true
        }
    }
}
