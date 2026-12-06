// wisp's remote bootstrap on the phone, as Android's Bootstrap.java: plugins/machines/core/bootstrap.sh, the same file
// desktop wisp sends. The app's build fills __VERSION__ and __DIST__ (the Xcode build phase); this fills the rest per
// computer, and reads where a saved computer is.
import Foundation

public enum Bootstrap {
    /// api "any": the phone takes whichever wisp runs there; the sync welcome decides if it fits.
    public static func fill(_ template: String, port: Int, command: String) -> String {
        let c = command.trimmingCharacters(in: .whitespaces)
        return template
            .replacingOccurrences(of: "__PORT__", with: String(port))
            .replacingOccurrences(of: "__INSTALL__", with: "1")
            .replacingOccurrences(of: "__API__", with: "any")
            .replacingOccurrences(of: "__CMD__", with: c.isEmpty ? "''" : shq(c))
    }

    /// POSIX single quotes, as plugins/machines/core/src/shell.rs shq.
    public static func shq(_ s: String) -> String {
        "'" + s.replacingOccurrences(of: "'", with: "'\\''") + "'"
    }

    /// One string field ("token" or "peer") of server.json, or "" when it has none.
    public static func field(_ json: String, _ name: String) -> String {
        guard let data = json.data(using: .utf8),
              let o = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let v = o[name] as? String else { return "" }
        return v
    }

    /// Where a saved SSH computer is: `you@host` or `you@host:2222`, as the computers screen saves it.
    public struct Target: Equatable {
        public let user: String
        public let host: String
        public let sshPort: Int
    }

    public static func target(_ raw: String, defaultPort: Int) -> Target {
        let s = raw.trimmingCharacters(in: .whitespaces)
        var user = ""
        var rest = Substring(s)
        if let at = s.lastIndex(of: "@"), at > s.startIndex {
            user = String(s[..<at])
            rest = s[s.index(after: at)...]
        }
        // host[:port]; an IPv6 literal comes as [::1] or [::1]:2222
        var host = String(rest)
        var port = defaultPort
        if rest.hasPrefix("["), let close = rest.firstIndex(of: "]") {
            host = String(rest[rest.index(after: rest.startIndex)..<close])
            let after = rest[rest.index(after: close)...]
            if after.hasPrefix(":"), let p = Int(after.dropFirst()) { port = p }
        } else if let colon = rest.lastIndex(of: ":"), rest.filter({ $0 == ":" }).count == 1, let p = Int(rest[rest.index(after: colon)...]) {
            host = String(rest[..<colon])
            port = p
        }
        return Target(user: user, host: host, sshPort: port)
    }
}
