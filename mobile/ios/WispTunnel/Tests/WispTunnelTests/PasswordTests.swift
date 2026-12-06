// The password sign-in (ADR-0179 §1.4), against an in-process swift-nio-ssh server: a real sshd would need the
// user's own password. It takes only `password` ("pw"), records each exec and what came on its stdin, and answers
// the add-the-key command with exit 0 and anything else with 1 (so the connect ends there, as the test wants).
import Crypto
import Foundation
import NIOCore
import NIOPosix
import NIOSSH
import XCTest
@testable import WispTunnel

final class PasswordSSHD: @unchecked Sendable {
    struct Exec {
        let command: String
        let stdin: String
    }

    let group = MultiThreadedEventLoopGroup(numberOfThreads: 1)
    private(set) var port = 0
    private let lock = NSLock()
    private var _execs: [Exec] = []
    private var server: Channel?
    var execs: [Exec] {
        lock.lock()
        defer { lock.unlock() }
        return _execs
    }

    init(password: String) throws {
        let hostKey = NIOSSHPrivateKey(ed25519Key: .init())
        let auth = PasswordOnly(password: password)
        let s = try ServerBootstrap(group: group)
            .childChannelOption(ChannelOptions.allowRemoteHalfClosure, value: true)
            .childChannelInitializer { ch in
                ch.eventLoop.makeCompletedFuture {
                    let ssh = NIOSSHHandler(role: .server(.init(hostKeys: [hostKey], userAuthDelegate: auth)), allocator: ch.allocator) { child, _ in
                        child.eventLoop.makeCompletedFuture {
                            try child.pipeline.syncOperations.addHandler(ExecRecorder { exec in
                                self.lock.lock()
                                self._execs.append(exec)
                                self.lock.unlock()
                                return exec.command == Tunnel.addKey ? 0 : 1
                            })
                        }
                    }
                    try ch.pipeline.syncOperations.addHandler(ssh)
                }
            }
            .bind(host: "127.0.0.1", port: 0).wait()
        server = s
        port = s.localAddress?.port ?? 0
    }

    func stop() {
        try? server?.close().wait()
        try? group.syncShutdownGracefully()
    }
}

final class PasswordOnly: NIOSSHServerUserAuthenticationDelegate, @unchecked Sendable {
    let password: String
    init(password: String) { self.password = password }
    var supportedAuthenticationMethods: NIOSSHAvailableUserAuthenticationMethods { .password }
    func requestReceived(request: NIOSSHUserAuthenticationRequest, responsePromise: EventLoopPromise<NIOSSHUserAuthenticationOutcome>) {
        if case .password(let p) = request.request, p.password == password {
            responsePromise.succeed(.success)
        } else {
            responsePromise.succeed(.failure)
        }
    }
}

/// One session channel: its exec command and stdin until EOF, then the exit status `answer` gives.
final class ExecRecorder: ChannelDuplexHandler, @unchecked Sendable {
    typealias InboundIn = SSHChannelData
    typealias OutboundIn = SSHChannelData
    typealias OutboundOut = SSHChannelData
    private var command: String?
    private var stdin = ""
    private let answer: (PasswordSSHD.Exec) -> Int

    init(answer: @escaping (PasswordSSHD.Exec) -> Int) { self.answer = answer }

    func handlerAdded(context: ChannelHandlerContext) {
        _ = context.channel.setOption(ChannelOptions.allowRemoteHalfClosure, value: true)
    }

    func channelRead(context: ChannelHandlerContext, data: NIOAny) {
        let d = unwrapInboundIn(data)
        if case .byteBuffer(let b) = d.data, d.type == .channel { stdin += String(buffer: b) }
    }

    func userInboundEventTriggered(context: ChannelHandlerContext, event: Any) {
        if let e = event as? SSHChannelRequestEvent.ExecRequest {
            command = e.command
            if e.wantReply { context.triggerUserOutboundEvent(ChannelSuccessEvent(), promise: nil) }
            if e.command != Tunnel.addKey { finish(context) } // nothing to read: answer now
        } else if case ChannelEvent.inputClosed = event {
            finish(context)
        } else {
            context.fireUserInboundEventTriggered(event)
        }
    }

    private func finish(_ context: ChannelHandlerContext) {
        guard let command else { return }
        self.command = nil
        let status = answer(.init(command: command, stdin: stdin))
        context.triggerUserOutboundEvent(SSHChannelRequestEvent.ExitStatus(exitStatus: status), promise: nil)
        context.close(promise: nil)
    }
}

final class PasswordTests: XCTestCase {
    func testThePasswordIsDroppedOnceTheKeyIsAdded() throws {
        let srv = try PasswordSSHD(password: "pw")
        defer { srv.stop() }
        let phone = SshKey.generate()
        let lock = NSLock()
        var lines: [String] = []
        let ended = expectation(description: "the connect went past the sign-in")
        ended.assertForOverFulfill = false
        let t = Tunnel(host: "127.0.0.1", sshPort: srv.port, user: "me", password: "pw", port: 4477, script: "true", key: phone,
                       hostKeys: HostTrust(known: MemoryKnownHosts(), pinned: nil)) { line in
            lock.lock()
            lines.append(line)
            lock.unlock()
            if line.hasPrefix("@@wisp fail") { ended.fulfill() }
        }
        XCTAssertTrue(t.hasPassword)
        t.start()
        defer { t.stop() }
        wait(for: [ended], timeout: 20)
        lock.lock()
        let seen = lines
        lock.unlock()
        XCTAssertTrue(seen.contains("@@wisp keyed"), "\(seen)")
        XCTAssertFalse(t.hasPassword, "the password is dropped once the phone's key is there")
        let first = srv.execs.first
        XCTAssertEqual(first?.command, Tunnel.addKey, "the first exec adds the phone's key")
        XCTAssertEqual(first?.stdin, SshKey.authorizedKey(phone) + "\n")
    }

    func testAWrongPasswordSaysSo() throws {
        let srv = try PasswordSSHD(password: "pw")
        defer { srv.stop() }
        let failed = expectation(description: "refused")
        failed.assertForOverFulfill = false
        var line = ""
        let t = Tunnel(host: "127.0.0.1", sshPort: srv.port, user: "me", password: "nope", port: 4477, script: "true", key: SshKey.generate(),
                       hostKeys: HostTrust(known: MemoryKnownHosts(), pinned: nil)) { l in
            if l.hasPrefix("@@wisp fail") {
                line = l
                failed.fulfill()
            }
        }
        t.start()
        defer { t.stop() }
        wait(for: [failed], timeout: 20)
        XCTAssertTrue(line.contains("Authentication failed:") && line.contains("and the password"), line)
        XCTAssertTrue(srv.execs.isEmpty, "nothing ran")
    }
}
