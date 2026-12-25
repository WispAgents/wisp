# What ten git worktrees cost in disk space

A worktree per coding agent sounds expensive: ten agents, ten copies of the project. We measured it on an empty disk image, so that nothing else on the computer could blur the numbers.

The short answer: the source code is cheap. `node_modules` is the bill, and you can get it close to zero.

## The source files

We used our own repo, with 7,815 tracked files, cloned without its older history.

| | Disk | Time |
|---|---|---|
| Ten worktrees | 2,107 MB | 18.9 s |
| One more full clone | 339 MB | 10.1 s |

Each worktree cost about 210 MB, the size of the files themselves. A clone also copies the history, 130 MB here even with one commit of it. In a repo with years of commits, that gap gets much wider.

## The dependencies

Then we made a new project with Next.js, React, TypeScript, ESLint and Tailwind. Its `node_modules` came to 402 MB in 12,651 files, about twice what our whole source tree takes.

We filled a second worktree's `node_modules` in three ways:

| Way | Extra disk | Time |
|---|---|---|
| `npm ci`, packages already in the cache | 426 MB | 4.5 to 10.5 s |
| `cp -cR`, a copy-on-write copy | About 0 MB | 1.7 to 3.3 s |
| `pnpm install --offline` | 5 MB | 3.7 s |

With npm, ten worktrees of this project would need over 4 GB for dependencies. With either of the others, they'd need about as much as one.

## Why the copy is free

`cp -c` asks the Mac's file system (APFS) for a clone. Both folders point at the same data on disk, and a file only takes new space when one side changes it. Unlike a link, the two stay separate: an agent that edits a package in its worktree doesn't touch yours.

```sh
git worktree add -b task ../task
cp -cR node_modules ../task/node_modules
```

On Linux, `cp -R --reflink=auto` does the same on file systems that support it, such as Btrfs and XFS, and makes an ordinary copy elsewhere. We only measured the Mac.

The copy matches your current lockfile. If the agent's branch changes dependencies, run the install in its worktree afterwards.

## Don't trust du

`du` counts shared data once for every folder that uses it. It reported 394 MB for the pnpm worktree that really took 5 MB. To see the true cost, compare the free space on the disk before and after:

```sh
df -k . ; pnpm install --offline ; df -k .
```

## Why not link to one node_modules?

A symlink to the main folder's `node_modules` costs nothing, and loading Next.js through it worked in our test. But every agent then shares one real folder. When one of them installs or upgrades a package, it changes for all the others in the middle of their work.

## What to do

1. Use worktrees rather than clones.
2. On a Mac, copy `node_modules` with `cp -cR`, or use pnpm.
3. Remove worktrees when their work is merged, but [check what's in them first](/blog/git-worktree-remove-deletes-files.html).

Disk is the easy part. Ports, databases and the stash [aren't separate either](/blog/what-git-worktrees-dont-isolate.html).

We make [Wisp Agents](/), which creates a worktree for each agent's task and can run your own setup commands in it, including the `cp` above. [How to set that up](/docs/guides/run/worktrees-and-shipping/).

*Measured on an Apple M2 with macOS, git 2.56.1, Node 25.8.1 and pnpm 12.30.1, on an APFS disk image. Timings are from one to three runs, so treat them as rough. An AI agent ran the measurements and drafted this post.*
