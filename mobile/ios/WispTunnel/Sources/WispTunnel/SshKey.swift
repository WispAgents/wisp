// The phone's SSH key and the fingerprints shown for keys (ADR-0179 §1.2), as Android's Keys.java: one Ed25519 key
// per phone, its OpenSSH line for authorized_keys, and `SHA256:…` the way `ssh-keygen -lf` prints it.
import Crypto
import Foundation
import NIOSSH

public enum SshKey {
    /// A new key; its 32-byte raw form is what the app keeps in the Keychain.
    public static func generate() -> Curve25519.Signing.PrivateKey {
        Curve25519.Signing.PrivateKey()
    }

    public static func load(raw: Data) throws -> Curve25519.Signing.PrivateKey {
        try Curve25519.Signing.PrivateKey(rawRepresentation: raw)
    }

    /// `ssh-ed25519 AAAA… wisp-phone`: the line added to `~/.ssh/authorized_keys`.
    public static func authorizedKey(_ key: Curve25519.Signing.PrivateKey) -> String {
        String(openSSHPublicKey: NIOSSHPrivateKey(ed25519Key: key).publicKey) + " wisp-phone"
    }

    /// `SHA256:<base64 without padding>` of the key's SSH wire form.
    public static func fingerprint(_ key: NIOSSHPublicKey) -> String {
        fingerprint(openSSH: String(openSSHPublicKey: key))
    }

    /// The same, from an OpenSSH line (`type base64 [comment]`); "" when it isn't one.
    public static func fingerprint(openSSH line: String) -> String {
        let parts = line.split(separator: " ")
        guard parts.count >= 2, let blob = Data(base64Encoded: String(parts[1])) else { return "" }
        let sha = Data(SHA256.hash(data: blob))
        return "SHA256:" + sha.base64EncodedString().replacingOccurrences(of: "=", with: "")
    }
}
