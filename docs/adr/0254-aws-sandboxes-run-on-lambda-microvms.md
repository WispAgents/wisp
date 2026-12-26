# ADR-0254: AWS sandboxes can run on Lambda MicroVMs

- Status: accepted
- Date: 2026-12-26
- Source: owner, 2026-12-26: "make sure we have the fastest sandboxing solution with our own grid or when working with
  other providers"
- Builds on: ADR-0192 (BYOC sandboxes), ADR-0253 (a sandbox does the task first)

## Context

On AWS a sandbox was an ECS Fargate task. Measured through wisp in eu-north-1, making one took 90.6 s of a 91.9 s wait:
Fargate gives a task a network interface, pulls the 1.3 GB image each time and starts it. Nothing on our side shortens
that much.

Lambda MicroVMs boot an image once, snapshot it, and start each MicroVM from the snapshot. One per sandbox, isolated by
Firecracker, up to 8 hours, reached at an HTTPS address of its own through AWS's proxy.

## Decision

1. **A second AWS provider, `aws-microvm`**, in wisp.sandbox-aws, sharing sign-in, detection and signing with Fargate's
   `aws`. A destination made on Fargate stays there. Fargate stays for sandboxes that must outlive 8 hours or sit in the
   user's own subnets.
2. **Setup builds the image.** A bucket (`wisp-sandbox-<account>-<region>`), a role only this account's Lambda can take on
   that reads that bucket and writes build logs, and an image `FROM` the sandbox image with a small hook server. A few
   minutes, once; setting it up again builds a new version.
3. **Nothing that's a sandbox's own is in the snapshot.** A process kept running through it would give every sandbox the same
   ids, tokens and random state. So at build time wisp runs once and is stopped and its home
   emptied. Lambda's run hook starts it for each sandbox with that sandbox's claim and deadline.
   **Its programs are in memory, not on disk.** A resumed MicroVM reads its disk at about 15 MB/s, and its page cache, mapped
   and locked files are dropped before the snapshot; only real memory comes back at once. So the image runs what a
   task's first minute runs (git, wisp, the agents), and every program file those read moves to a tmpfs, bound over its
   own path. It takes the MicroVM's OS capabilities to mount; wisp and its agents still run as uid 1000 with none. An
   image that can't mount starts from disk, slower.
4. **Still nothing secret through AWS.** The run hook's payload is what a Fargate task's overrides were: the claim's hash and
   the deadline. Sign-ins and env go in the claim. The MicroVM has no execution role.
5. **`SandboxProvider::access`**: headers a request needs besides the bearer, and until when. AWS's proxy wants a token of at
   most an hour; the `sandbox-http` transport asks for it and renews it. Most providers need none, the default. The token
   opens wisp's port only, never the hook server's.
6. **One image per destination and computer.** AWS can't tag a MicroVM, so its image is what says whose it is.
7. **It never suspends** for now: it's deleted with its task or at its deadline, as on Fargate.

## Consequences

- TLS is AWS's own certificate, so there is no pin to fetch, and no security group or public IP to open.
- AWS's proxy sees requests in the clear, as Cloud Run's and Azure's do.
- `flate2`'s CRC and `sha2`, both in the workspace already, are now used by the AWS core.
- An image is as new as its last setup. A sandbox's wisp is then that version until the destination is set up again.
- `spikes/sandbox-bench` measures it like every other destination: 6.8 s from Send to a ready task (median of 3,
  `results/aws-microvm.json`), where Fargate took 91.9 s (`results/aws-fargate.json`, one run).

## Not chosen

- **Our own gVisor snapshots on the grid**: a container there reaches its first process in 0.33 s; restoring one took
  0.8–1.1 s. There is no boot left worth skipping once ADR-0253 is in.
- **Docker Sandboxes**: 8.5–9.5 s to create one, and it needs `/dev/kvm`, which the grid's server hasn't.
