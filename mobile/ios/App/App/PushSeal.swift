import CryptoKit
import Foundation
import Security

/// The iPhone's half of a sealed push note (ADR-0180, ADR-0065 §3; plugins/push/core/src/seal.rs is wisp's half):
/// the phone's own X25519 key pair, made once and kept in the Keychain (this device only, readable after the first
/// unlock so the Notification Service Extension can open a note on a locked phone), and HPKE's open (RFC 9180, base
/// mode, DHKEM(X25519, HKDF-SHA256) / HKDF-SHA256 / ChaCha20-Poly1305, info "wisp push v1", the collapse key as
/// associated data). Built into the app and into the extension (Notes), which share the Keychain group.
enum PushSeal {
    /// plugins/push/api HPKE_INFO
    static let info = Data("wisp push v1".utf8)
    /// what a note's target travels under in a notification's userInfo (NotificationsPlugin.targetKey's value)
    static let targetKey = "wisp.target"
    private static let service = "dev.trywisp.mobile"
    private static let account = "push/key"
    private static let encLen = 32

    private static var query: [String: Any] {
        [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: service, kSecAttrAccount as String: account]
    }

    private static func secret() -> Data? {
        var q = query
        q[kSecReturnData as String] = true
        q[kSecMatchLimit as String] = kSecMatchLimitOne
        var out: AnyObject?
        guard SecItemCopyMatching(q as CFDictionary, &out) == errSecSuccess else { return nil }
        return out as? Data
    }

    /// This phone's public key, base64url (what `push.pair` sends): the kept pair's, or a new one made and kept now.
    @available(iOS 17, *)
    static func publicKey() throws -> String {
        if let s = secret(), let k = try? Curve25519.KeyAgreement.PrivateKey(rawRepresentation: s) {
            return b64u(k.publicKey.rawRepresentation)
        }
        let k = Curve25519.KeyAgreement.PrivateKey()
        var add = query
        add[kSecValueData as String] = k.rawRepresentation
        add[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        SecItemDelete(query as CFDictionary)
        let status = SecItemAdd(add as CFDictionary, nil)
        guard status == errSecSuccess else {
            throw NSError(domain: NSOSStatusErrorDomain, code: Int(status), userInfo: [NSLocalizedDescriptionKey: "The notification key couldn’t be kept (\(status))."])
        }
        return b64u(k.publicKey.rawRepresentation)
    }

    /// `sealed` (base64url: the 32-byte encapsulated key, then the ciphertext) opened with this phone's key for
    /// `collapse`: the note's JSON (`{title, body, target, choices, reply?}`), or nil when it isn't for this key.
    @available(iOS 17, *)
    static func open(_ sealed: String, collapse: String) -> [String: Any]? {
        guard let raw = unb64u(sealed), raw.count > encLen, let s = secret(),
              let sk = try? Curve25519.KeyAgreement.PrivateKey(rawRepresentation: s) else { return nil }
        guard var r = try? HPKE.Recipient(privateKey: sk, ciphersuite: .Curve25519_SHA256_ChachaPoly, info: info, encapsulatedKey: raw.prefix(encLen)),
              let plain = try? r.open(raw.dropFirst(encLen), authenticating: Data(collapse.utf8)) else { return nil }
        return (try? JSONSerialization.jsonObject(with: plain)) as? [String: Any]
    }

    /// The notification id for a task: its bare id (what follows a key's `<peer>:`), the relay's `apns-collapse-id`, so
    /// a pushed note and the app's own one for the same task replace each other instead of showing twice.
    static func noteId(_ tag: String) -> String {
        guard let i = tag.firstIndex(of: ":") else { return tag }
        let bare = tag[tag.index(after: i)...]
        return bare.isEmpty ? tag : String(bare)
    }

    /// A note's target (`{task: id}`) as the JSON string a tap hands the page (WispSsh's `open` event).
    static func targetJSON(_ note: [String: Any]) -> String? {
        guard let t = note["target"] as? [String: Any], JSONSerialization.isValidJSONObject(t),
              let d = try? JSONSerialization.data(withJSONObject: t) else { return nil }
        return String(data: d, encoding: .utf8)
    }

    static func b64u(_ d: Data) -> String {
        d.base64EncodedString().replacingOccurrences(of: "+", with: "-").replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "")
    }

    static func unb64u(_ s: String) -> Data? {
        var t = s.replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
        while t.count % 4 != 0 { t += "=" }
        return Data(base64Encoded: t)
    }
}
