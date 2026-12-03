# ADR-0161: *Add to your phone*: a QR that signs the phone in through the grid, or pins SSH

- Status: accepted
- Date: 2026-12-03
- Source: the owner opened *Add computer* on the phone. It says to scan a QR code from wisp on the computer
  (Machines → Add to your phone), and there was no QR code anywhere in the desktop app. ADR-0065 §2 specified that QR;
  the phone half (scanner, `wisp+ssh://` parser, host-key pin) shipped and the desktop half never did. Then the owner
  asked for a **wisp Grid** way, picked by default, that asks you to sign in to the grid first. The owner chose
  **one scan signs the phone in** (a one-time code minted by the grid) over a QR that only names the grid.
  Completes ADR-0065 §2.1 and adds to §2.3.

## Context

The phone's *Scan from your computer* read only `wisp+ssh://you@host[:port]?fp=SHA256:…&name=…`
(`mobile/web/src/pair.ts`). Nothing on the desktop produced it. Reaching a computer through the grid took a separate
sign-in on the phone: the device flow in the phone's browser with GitHub or Google.

## Decision

1. **Machines → Add to your phone** (under *Here* in the Machines dialog, and *Show QR code* in Settings → Machines).
   It has one switch of ways, in this order: **wisp Grid** (the default), **Tailscale** and **Same Wi-Fi**. Steps
   above the QR say what the phone does for the way that's picked.
2. **The grid way is wisp.grid-client's UI**, in a new additive slot, `shell.settings:phone` (`machines.phone`). The
   Machines plugin never imports grid-client. When nothing fills the slot, the switch has only the SSH ways.
   - If this computer isn't signed in to a grid, the slot shows grid-client's sign-in (the same block as Settings →
     Machines). If it's signed in but not on the grid, it shows *Add to grid*. Then it shows the QR.
   - **The QR is `wisp+grid://<grid host>?pair=wgp_…&name=<computer>`.** `grid-client.phonePair` asks the grid
     (`POST /api/device/pair`, the computer's device token) for a **one-time code**. The pane replaces the code 15 s
     before it expires. `phonePair` is `uiOnly`: a code that signs a phone in must not sit in an agent transcript.
   - **The grid** keeps a code as its SHA-256 in `device_pairings` (migration 25), with its account and the device
     that asked. It lives **2 minutes**, is **used once**, and an account has at most **5 waiting** codes. Only a
     device token may ask (a box or a browser session may not).
     `POST /api/device/pair/redeem` (public, 10 tries per address per window, CORS like the rest of `/api/`) takes
     `{code, name}`. In one transaction it consumes the code, adds a device for the same account, and audits
     `device.pair` (with the asking device). It answers exactly as `/api/device/token` does, so the phone keeps one
     path. A used or old code is `400 invalid_grant`.
   - **The phone** parses `wisp+grid://` (`fromGridCode`). The grid is `https`, or `http` on a loopback grid, as its
     own grid field reads an address. It redeems the code (`redeemPair`) and finishes exactly like the browser
     sign-in (`finish` in `cloud-accounts.ts`): the token sealed in the Keystore, the account's card, and its
     computers saved. No browser opens. A used or old code tells you to show the QR again.
3. **The SSH ways** come from a read-only command, `machines.phoneCode`, with one code per way: the tailnet name,
   then `hostname`. A way whose host key can't be read has no code.
   - **The pinned key is `ssh-ed25519`.** That's the key the phone's sshj 0.41.2 offers first. It's read from
     `/etc/ssh/ssh_host_ed25519_key.pub` and hashed as `ssh-keygen -l` prints it.
   - **Through Tailscale SSH**, the tailnet answers with tailscale's own key, so that code pins the `ssh-ed25519`
     in `tailscale status --json` `Self.SSH_HostKeys`. If tailscale doesn't list one, there is no code: a pin the
     phone would refuse is worse than no pin.
   - When sshd doesn't answer, the pane says how to turn on Remote Login. With no readable key, it gives the
     address to type instead.
4. **The host encodes QR codes** with the `qrcode` crate (`=0.15.0`, MIT/Apache-2.0, `default-features = false`:
   no image, svg or other dependencies), at error correction M. It sends the modules as rows of `0`/`1` (from
   `wisp-machines-core::phone` and `wisp-grid-client-core`). That keeps a QR library out of the UI bundle
   (ADR-0011) and lets the CLI or TUI show the same code later. **The kit's `QrCode`** draws the rows as one SVG
   path in a 4-module quiet zone, black on white in both themes (new tokens `--qr-paper` and `--qr-ink`; many
   scanners refuse an inverted QR).

## Consequences

- One scan, and the phone sees every computer on the account, this one included, from anywhere. It needs no SSH,
  no VPN and no browser on the phone.
- While it lives, a pairing code is a credential: whoever scans the screen within 2 minutes gets a device on the
  account. That device shows on the account page like any other and is removed the same way. The audit line names
  the computer that showed the code.
- The grid needs a deploy, and the phone needs a release, before the grid way works with grid.trywisp.dev. An
  older grid answers 404 to `/api/device/pair`, and the pane says the grid is older. An older phone app treats
  `wisp+grid://` as a code that isn't wisp's and offers to type the address.
- Windows has no `/etc/ssh` and isn't a supported SSH target (ADR-0065: the bootstrap needs `sh`), so it gets no SSH
  code. The grid way works there.
