// The iPhone's SSH tunnel against this Mac's own sshd (ADR-0179 checks), run as the user on a spare port with its own
// host key, authorized_keys and WISP_HOME in a temp folder: nothing on the Mac changes. A fake wisp (python3) answers
// /api/health with its version; the "bootstrap" script starts it and says `@@wisp ready`, as the real one does.
import Crypto
import Foundation
import NIOSSH
import XCTest
@testable import WispTunnel

final class SSHD {
    let dir: URL
    let port: Int
    let wispPort: Int
    let hostLine: String
    private var proc: Process?

    /// `auth`: lines for sshd_config's sign-in part.
    init(authorized: [String], auth: [String] = ["PubkeyAuthentication yes", "PasswordAuthentication no", "KbdInteractiveAuthentication no"]) throws {
        dir = FileManager.default.temporaryDirectory.appendingPathComponent("wisp-sshd-\(UUID().uuidString.prefix(8))")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        port = Self.freePort()
        wispPort = Self.freePort()
        try Self.run("/usr/bin/ssh-keygen", ["-q", "-t", "ed25519", "-N", "", "-f", dir.appendingPathComponent("host").path])
        hostLine = try String(contentsOf: dir.appendingPathComponent("host.pub"), encoding: .utf8)
        try (authorized.joined(separator: "\n") + "\n").write(to: dir.appendingPathComponent("authorized_keys"), atomically: true, encoding: .utf8)
        try #"{"token":"t0k","peer":"peer-1","port":\#(wispPort)}"#.write(to: dir.appendingPathComponent("server.json"), atomically: true, encoding: .utf8)
        let config = [
            "Port \(port)", "ListenAddress 127.0.0.1", "HostKey \(dir.path)/host", "PidFile \(dir.path)/pid",
            "AuthorizedKeysFile \(dir.path)/authorized_keys", "UsePAM no", "StrictModes no", "LogLevel DEBUG1",
            "SetEnv WISP_HOME=\(dir.path)", "AllowTcpForwarding yes",
        ] + auth
        try config.joined(separator: "\n").write(to: dir.appendingPathComponent("sshd_config"), atomically: true, encoding: .utf8)
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/usr/sbin/sshd")
        p.arguments = ["-D", "-e", "-f", dir.appendingPathComponent("sshd_config").path]
        FileManager.default.createFile(atPath: dir.appendingPathComponent("log").path, contents: nil)
        p.standardError = FileHandle(forWritingAtPath: dir.appendingPathComponent("log").path)
        try p.run()
        proc = p
        // one probe at a time until it answers (each probe is a connection sshd forks for: MaxStartups drops past 10)
        for _ in 0..<50 {
            if Self.listening(port) { break }
            Thread.sleep(forTimeInterval: 0.1)
        }
    }

    /// The fake wisp: answers any GET with its version (and the bearer it got), on wispPort.
    var fakeWisp: String {
        """
        python3 -c 'import http.server,json,sys
        class H(http.server.BaseHTTPRequestHandler):
            def do_GET(s):
                b=json.dumps({"version":"9.9.9","auth":s.headers.get("Authorization","")}).encode()
                s.send_response(200);s.send_header("Content-Type","application/json");s.send_header("Content-Length",str(len(b)));s.end_headers();s.wfile.write(b)
            def log_message(s,*a): pass
        http.server.HTTPServer(("127.0.0.1",\(wispPort)),H).serve_forever()' >/dev/null 2>&1 &
        echo $! > "$WISP_HOME/wisp.pid"
        """
    }

    /// A script like bootstrap.sh's ending: start wisp unless it answers, say ready, hold the session with `cat`.
    var script: String {
        """
        say() { printf '@@wisp %s\\n' "$*"; }
        say step ssh done test
        curl -s --max-time 1 http://127.0.0.1:\(wispPort)/ >/dev/null 2>&1 || { \(fakeWisp)
        }
        for i in 1 2 3 4 5 6 7 8 9 10; do curl -s --max-time 1 http://127.0.0.1:\(wispPort)/ >/dev/null 2>&1 && break; sleep 0.3; done
        say ready 9.9.9 $$
        cat
        """
    }

    func stopWisp() {
        if let pid = try? String(contentsOf: dir.appendingPathComponent("wisp.pid"), encoding: .utf8).trimmingCharacters(in: .whitespacesAndNewlines) {
            _ = try? Self.run("/bin/kill", [pid])
        }
    }

    var log: String { (try? String(contentsOf: dir.appendingPathComponent("log"), encoding: .utf8)) ?? "" }

    deinit {
        stopWisp()
        proc?.terminate()
        try? FileManager.default.removeItem(at: dir)
    }

    static func run(_ exe: String, _ args: [String]) throws {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: exe)
        p.arguments = args
        try p.run()
        p.waitUntilExit()
    }

    static func freePort() -> Int {
        let s = socket(AF_INET, SOCK_STREAM, 0)
        defer { close(s) }
        var a = sockaddr_in()
        a.sin_family = sa_family_t(AF_INET)
        a.sin_addr.s_addr = inet_addr("127.0.0.1")
        a.sin_port = 0
        var len = socklen_t(MemoryLayout<sockaddr_in>.size)
        _ = withUnsafePointer(to: &a) { $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { bind(s, $0, len) } }
        _ = withUnsafeMutablePointer(to: &a) { $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { getsockname(s, $0, &len) } }
        return Int(UInt16(bigEndian: a.sin_port))
    }

    static func listening(_ port: Int) -> Bool {
        let s = socket(AF_INET, SOCK_STREAM, 0)
        defer { close(s) }
        var a = sockaddr_in()
        a.sin_family = sa_family_t(AF_INET)
        a.sin_addr.s_addr = inet_addr("127.0.0.1")
        a.sin_port = UInt16(port).bigEndian
        return withUnsafePointer(to: &a) { $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { connect(s, $0, socklen_t(MemoryLayout<sockaddr_in>.size)) } } == 0
    }
}

/// The tunnel's lines, waited on.
final class Seen: @unchecked Sendable {
    private var lines: [String] = []
    private let cond = NSCondition()

    func add(_ s: String) {
        cond.lock()
        lines.append(s)
        cond.broadcast()
        cond.unlock()
    }

    var all: [String] {
        cond.lock()
        defer { cond.unlock() }
        return lines
    }

    /// The first line (from `from` on) with this prefix, within `seconds`.
    @discardableResult
    func wait(_ prefix: String, from: Int = 0, seconds: Double = 20) -> String? {
        let until = Date().addingTimeInterval(seconds)
        cond.lock()
        defer { cond.unlock() }
        while true {
            if let l = lines.dropFirst(from).first(where: { $0.hasPrefix(prefix) }) { return l }
            if !cond.wait(until: until) { return nil }
        }
    }
}

final class TunnelTests: XCTestCase {
    let phone = SshKey.generate()

    private func tunnel(_ d: SSHD, key: Curve25519.Signing.PrivateKey? = nil, password: String? = nil, known: KnownHosts = MemoryKnownHosts(), pinned: String? = nil, seen: Seen) -> Tunnel {
        Tunnel(host: "127.0.0.1", sshPort: d.port, user: NSUserName(), password: password, port: d.wispPort, script: d.script,
               key: key ?? phone, hostKeys: HostTrust(known: known, pinned: pinned), out: seen.add)
    }

    func testThePublicKeyIsTheOpenSshLine() throws {
        let line = SshKey.authorizedKey(phone)
        XCTAssertTrue(line.hasPrefix("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5"))
        XCTAssertTrue(line.hasSuffix(" wisp-phone"))
        // the fingerprint ssh-keygen prints for that line is the one the page shows
        let f = FileManager.default.temporaryDirectory.appendingPathComponent("phone-\(UUID().uuidString).pub")
        try line.write(to: f, atomically: true, encoding: .utf8)
        defer { try? FileManager.default.removeItem(at: f) }
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/usr/bin/ssh-keygen")
        p.arguments = ["-lf", f.path]
        let pipe = Pipe()
        p.standardOutput = pipe
        try p.run()
        p.waitUntilExit()
        let printed = String(decoding: pipe.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
        XCTAssertTrue(printed.contains(SshKey.fingerprint(openSSH: line)), printed)
    }

    func testTheForwardReachesWispsLoopback() throws {
        let d = try SSHD(authorized: [SshKey.authorizedKey(phone)])
        let seen = Seen()
        let t = tunnel(d, seen: seen)
        t.start()
        defer { t.stop() }
        XCTAssertNotNil(seen.wait("@@wisp open"), seen.all.joined(separator: "\n") + "\n---\n" + d.log)
        XCTAssertEqual(seen.wait("@@wisp open"), "@@wisp open 9.9.9")
        XCTAssertEqual(t.state, "ready")
        XCTAssertEqual(t.token, "t0k")
        XCTAssertEqual(t.peer, "peer-1")
        // a request through the phone's end reaches wisp there with the bearer
        let data = try Data(contentsOf: URL(string: "http://127.0.0.1:\(t.localPort)/api/health")!)
        XCTAssertEqual((try JSONSerialization.jsonObject(with: data) as? [String: Any])?["version"] as? String, "9.9.9")
        XCTAssertFalse(seen.all.contains { $0.hasPrefix("@@wisp fail") })
    }

    /// ADR-0199: a My Stuff app's port is forwarded on the open session too, kept, and gone with the session.
    func testAMyStuffAppsPortIsForwardedOnTheOpenSession() throws {
        let d = try SSHD(authorized: [SshKey.authorizedKey(phone)])
        let appPort = SSHD.freePort()
        let site = FileManager.default.temporaryDirectory.appendingPathComponent("wisp-app-\(UUID().uuidString.prefix(8))")
        try FileManager.default.createDirectory(at: site, withIntermediateDirectories: true)
        try "my app".write(to: site.appendingPathComponent("index.html"), atomically: true, encoding: .utf8)
        let app = Process()
        app.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
        app.arguments = ["-m", "http.server", "\(appPort)", "--bind", "127.0.0.1", "--directory", site.path]
        app.standardError = FileHandle.nullDevice
        app.standardOutput = FileHandle.nullDevice
        try app.run()
        defer { app.terminate() }
        for _ in 0..<50 where !SSHD.listening(appPort) { Thread.sleep(forTimeInterval: 0.1) }
        let seen = Seen()
        let t = tunnel(d, seen: seen)
        XCTAssertThrowsError(try t.forwardPort(appPort), "not up yet")
        t.start()
        defer { t.stop() }
        XCTAssertNotNil(seen.wait("@@wisp open"), seen.all.joined(separator: "\n"))
        XCTAssertEqual(try t.forwardPort(d.wispPort), t.localPort, "wisp's own port is the tunnel itself")
        let here = try t.forwardPort(appPort)
        // the computer's app holds that port on this same machine: another one here, the same on the next ask
        XCTAssertTrue(here > 0 && here != appPort)
        XCTAssertEqual(try t.forwardPort(appPort), here)
        let body = try String(contentsOf: URL(string: "http://127.0.0.1:\(here)/index.html")!, encoding: .utf8)
        XCTAssertEqual(body, "my app")
        t.close() // the session drops: its forwards go with it
        for _ in 0..<20 where SSHD.listening(here) { Thread.sleep(forTimeInterval: 0.05) }
        XCTAssertFalse(SSHD.listening(here))
    }

    func testAChangedHostKeyIsRefused() throws {
        let d = try SSHD(authorized: [SshKey.authorizedKey(phone)])
        let known = MemoryKnownHosts()
        known.put(HostTrust.hostPort("127.0.0.1", d.port), "SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA")
        let seen = Seen()
        let t = tunnel(d, known: known, seen: seen)
        t.start()
        defer { t.stop() }
        let fail = try XCTUnwrap(seen.wait("@@wisp fail"))
        let now = SshKey.fingerprint(openSSH: d.hostLine)
        XCTAssertEqual(fail, "@@wisp fail ssh " + HostTrust.changed + now + ".")
        XCTAssertEqual(t.refusedKey, now)
        XCTAssertEqual(t.state, "failed")
        // Trust the new key: only the one shown
        XCTAssertFalse(HostTrust.trustNew(known, hostPort: HostTrust.hostPort("127.0.0.1", d.port), fingerprint: "SHA256:other", shown: t.refusedKey))
        XCTAssertTrue(HostTrust.trustNew(known, hostPort: HostTrust.hostPort("127.0.0.1", d.port), fingerprint: now, shown: t.refusedKey))
    }

    func testAKeyOtherThanTheQrPinIsRefused() throws {
        let d = try SSHD(authorized: [SshKey.authorizedKey(phone)])
        let seen = Seen()
        let t = tunnel(d, pinned: "SHA256:BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB", seen: seen)
        t.start()
        defer { t.stop() }
        let fail = try XCTUnwrap(seen.wait("@@wisp fail"))
        XCTAssertTrue(fail.hasPrefix("@@wisp fail ssh " + HostTrust.notPinned), fail)
    }

    func testARefusedKeyAsksForThePassword() throws {
        let d = try SSHD(authorized: [SshKey.authorizedKey(SshKey.generate())]) // another phone's key only
        let seen = Seen()
        let t = tunnel(d, seen: seen)
        t.start()
        defer { t.stop() }
        XCTAssertEqual(seen.wait("@@wisp fail"), "@@wisp fail ssh Authentication failed: the machine refused this phone’s key.", d.log)
    }

    func testKeyboardInteractiveOnlyIsRefusedWithTheFix() throws {
        let d = try SSHD(authorized: [], auth: ["PubkeyAuthentication no", "PasswordAuthentication no", "KbdInteractiveAuthentication yes"])
        let seen = Seen()
        let t = tunnel(d, password: "not-a-real-password", seen: seen)
        t.start()
        defer { t.stop() }
        let fail = try XCTUnwrap(seen.wait("@@wisp fail"))
        XCTAssertTrue(fail.contains("Copy this phone’s key"), fail)
        XCTAssertFalse(fail.contains("Authentication failed:"), "the page would ask for the password again: \(fail)")
    }

    func testTunnelsCloseAfterBackgroundTimeAndReopen() throws {
        let d = try SSHD(authorized: [SshKey.authorizedKey(phone)])
        let seen = Seen()
        let t = tunnel(d, seen: seen)
        t.start()
        defer { t.stop() }
        XCTAssertNotNil(seen.wait("@@wisp open"))
        let before = seen.all.count
        t.hold()
        XCTAssertEqual(seen.wait("@@wisp lost", from: before), "@@wisp lost " + Tunnel.heldLine)
        Thread.sleep(forTimeInterval: 2.5) // held: no retry on its own (the first retry would be after 2 s)
        XCTAssertNil(seen.all.dropFirst(before).first { $0.hasPrefix("@@wisp step ssh run") })
        XCTAssertEqual(t.state, "connecting")
        t.nudge()
        XCTAssertNotNil(seen.wait("@@wisp open", from: before), seen.all.joined(separator: "\n"))
        XCTAssertEqual(t.state, "ready")
    }

    func testWispStoppedThereIsStartedAgain() throws {
        Tunnel.watchMs = 400
        Tunnel.watchTimeoutMs = 500
        defer {
            Tunnel.watchMs = 15_000
            Tunnel.watchTimeoutMs = 5_000
        }
        let d = try SSHD(authorized: [SshKey.authorizedKey(phone)])
        let seen = Seen()
        let t = tunnel(d, seen: seen)
        t.start()
        defer { t.stop() }
        XCTAssertNotNil(seen.wait("@@wisp open"))
        let before = seen.all.count
        d.stopWisp()
        XCTAssertEqual(seen.wait("@@wisp lost", from: before), "@@wisp lost " + Tunnel.wispDownLine)
        XCTAssertNotNil(seen.wait("@@wisp open", from: before), seen.all.joined(separator: "\n"))
    }

    func testUnreachableWordsAreThePagesOwn() throws {
        let seen = Seen()
        let t = Tunnel(host: "127.0.0.1", sshPort: SSHD.freePort(), user: "me", password: nil, port: 4477, script: "",
                       key: phone, hostKeys: HostTrust(known: MemoryKnownHosts(), pinned: nil), out: seen.add)
        t.start()
        defer { t.stop() }
        XCTAssertEqual(seen.wait("@@wisp fail"), "@@wisp fail ssh Connection refused by 127.0.0.1:\(t.sshPort).")
    }
}

final class BootstrapTests: XCTestCase {
    func testTargets() {
        XCTAssertEqual(Bootstrap.target("me@mac.local", defaultPort: 22), .init(user: "me", host: "mac.local", sshPort: 22))
        XCTAssertEqual(Bootstrap.target("me@mac.local:2222", defaultPort: 22), .init(user: "me", host: "mac.local", sshPort: 2222))
        XCTAssertEqual(Bootstrap.target("me@[::1]:2200", defaultPort: 22), .init(user: "me", host: "::1", sshPort: 2200))
        XCTAssertEqual(Bootstrap.target("a@b@host", defaultPort: 22), .init(user: "a@b", host: "host", sshPort: 22))
    }

    func testFillQuotesTheCommand() {
        let s = Bootstrap.fill("P=__PORT__ I=__INSTALL__ A=__API__ C=__CMD__", port: 4477, command: "it's")
        XCTAssertEqual(s, "P=4477 I=1 A=any C='it'\\''s'")
        XCTAssertEqual(Bootstrap.fill("C=__CMD__", port: 1, command: " "), "C=''")
    }

    func testServerJsonFields() {
        XCTAssertEqual(Bootstrap.field(#"{"token":"a","peer":"b"}"#, "token"), "a")
        XCTAssertEqual(Bootstrap.field("not json", "token"), "")
    }
}

final class ReachTests: XCTestCase {
    let phone = SshKey.generate()

    private func make(_ reach: Reach, _ d: SSHD, id: String) -> () -> Tunnel {
        {
            var box: Tunnel?
            let t = Tunnel(host: "127.0.0.1", sshPort: d.port, user: NSUserName(), password: nil, port: d.wispPort, script: d.script,
                           key: self.phone, hostKeys: HostTrust(known: MemoryKnownHosts(), pinned: nil)) { text in
                if let box { reach.line(id: id, name: "Studio", tunnel: box, text: text) }
            }
            box = t
            return t
        }
    }

    func testTwoConnectsShareOneTunnelAndBothAreAnswered() throws {
        let d = try SSHD(authorized: [SshKey.authorizedKey(phone)])
        var events: [String] = []
        let lock = NSLock()
        let reach = Reach { _, state, _ in
            lock.lock()
            events.append(state)
            lock.unlock()
        }
        defer { reach.stopAll() }
        let a = expectation(description: "first"), b = expectation(description: "second")
        var got: [Reached] = []
        let answer: (XCTestExpectation) -> Reach.Answer = { e in { r in
            if case .success(let x) = r {
                lock.lock()
                got.append(x)
                lock.unlock()
            }
            e.fulfill()
        } }
        reach.connect(id: "s", name: "Studio", hasPassword: false, make: make(reach, d, id: "s"), answer: answer(a))
        reach.connect(id: "s", name: "Studio", hasPassword: false, make: make(reach, d, id: "s"), answer: answer(b))
        wait(for: [a, b], timeout: 20)
        XCTAssertEqual(got.count, 2)
        XCTAssertEqual(got.first, got.last)
        XCTAssertEqual(got.first?.token, "t0k")
        XCTAssertEqual(got.first?.dictionary["kind"] as? String, "ssh")
        XCTAssertEqual(reach.states, ["s": "ready"])
        lock.lock()
        XCTAssertTrue(events.contains("ready"))
        lock.unlock()
        // up already: answered at once from the same tunnel
        let c = expectation(description: "third")
        reach.connect(id: "s", name: "Studio", hasPassword: false, make: { XCTFail("no second tunnel"); return self.make(reach, d, id: "s")() }) { r in
            if case .success(let x) = r { XCTAssertEqual(x, got.first) }
            c.fulfill()
        }
        wait(for: [c], timeout: 2)
    }

    func testAFailureIsAnsweredInThePagesWordsAndDisconnectRejectsTheWaiting() throws {
        let d = try SSHD(authorized: [SshKey.authorizedKey(SshKey.generate())])
        let reach = Reach { _, _, _ in }
        defer { reach.stopAll() }
        let e = expectation(description: "refused")
        reach.connect(id: "s", name: "Studio", hasPassword: false, make: make(reach, d, id: "s")) { r in
            if case .failure(let f) = r { XCTAssertEqual(f.message, "Authentication failed: the machine refused this phone’s key.") } else { XCTFail("connected") }
            e.fulfill()
        }
        wait(for: [e], timeout: 20)
        XCTAssertEqual(Reach.failure("@@wisp fail tunnel Port 4477 is already in use on this phone."), "Port 4477 is already in use on this phone.")

        // still connecting (nothing answers at a non-routed address) when the page lets go: the call is answered
        let gone = expectation(description: "disconnected")
        let idle = expectation(description: "idle told")
        let r2 = Reach { _, state, _ in if state == "idle" { idle.fulfill() } }
        r2.connect(id: "far", name: "Far", hasPassword: false, make: {
            Tunnel(host: "10.255.255.1", sshPort: 22, user: "me", password: nil, port: 4477, script: "", key: self.phone,
                   hostKeys: HostTrust(known: MemoryKnownHosts(), pinned: nil)) { _ in }
        }) { r in
            if case .failure(let f) = r { XCTAssertEqual(f.message, "Disconnected.") } else { XCTFail("connected") }
            gone.fulfill()
        }
        r2.disconnect("far")
        wait(for: [gone, idle], timeout: 5)
        XCTAssertEqual(r2.states, [:])
    }
}
