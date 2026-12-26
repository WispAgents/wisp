# What git worktree remove deletes without asking

Coding agents leave worktrees behind, so sooner or later you clean them up. `git worktree remove` looks safe: it refuses when there are changes you haven't committed. We tried it on seven kinds of leftover work. It stopped us for three of them.

| What was in the worktree | `git worktree remove` | Can you get it back? |
|---|---|---|
| An untracked file | Refuses | Nothing lost |
| An edited tracked file | Refuses | Nothing lost |
| Ignored files: `.env`, a local database | **Deletes them, no warning** | No |
| Commits on a branch | Removes the folder | Yes, the branch stays |
| Commits on a detached HEAD | **Removes the folder, no warning** | Only with `git fsck`, for a while |
| A locked worktree | Refuses, and gives the reason | Nothing lost |
| A folder you deleted with `rm -rf` | Still listed until you prune | No |

## Ignored files go silently

This is the one to remember. We put an `.env` and a small database in a worktree. Both were ignored by git, so git saw a clean tree:

```sh
git -C ../c status --short     # prints nothing
git worktree remove ../c       # exit code 0
ls ../c                        # No such file or directory
```

An agent's worktree often holds things like that: a seeded database, a log of a failed run, a key you pasted in to test. Git never had a copy, so it can't give them back.

Look before you remove:

```sh
git -C ../k status --short --ignored
# !! .env
```

## Commits on no branch

Some tools start an agent on a detached HEAD, which means its commits belong to no branch. We committed there and removed the worktree. Git said nothing, and `git log --all` no longer showed the commit.

It was still in the repository, without a name:

```sh
git fsck --no-reflogs
# dangling commit 397fe6ae55d64a61cf505cc3d312cf072b606103
git branch rescued 397fe6a
```

Do that soon. Git deletes commits nothing points to when it next cleans up, after a grace period.

## rm -rf leaves a ghost

If you delete the folder yourself, git still thinks the worktree exists, and its branch can't be deleted:

```text
error: cannot delete branch 'h' used by worktree at '/private/tmp/wtlab/h'
```

`git worktree prune` clears it.

## A script that checks first

This removes a worktree only when nothing in it would be lost. It ignores `node_modules`, which you can always install again.

```sh
#!/bin/sh
# done.sh <worktree>
w=$1
[ -z "$(git -C "$w" status --porcelain --ignored | grep -v 'node_modules/$')" ] ||
  { echo "files would be lost:"; git -C "$w" status --short --ignored; exit 1; }
git -C "$w" merge-base --is-ancestor HEAD main ||
  { echo "commits not in main:"; git -C "$w" log --oneline main..HEAD; exit 1; }
git worktree remove "$w"
```

We ran it on three worktrees. It refused the one with an `.env`, refused the one with an unmerged commit, and removed the same one after the merge.

It has one blind spot. If you squash-merge pull requests, the branch's own commits never reach main, so the script will always refuse. That's the safe way to be wrong: check that the pull request merged, then remove the worktree by hand.

## If an agent is still using it

Lock it, and say why:

```sh
git worktree lock --reason "agent running" ../k
git worktree remove ../k
# fatal: cannot remove a locked working tree, lock reason: agent running
```

## Related

- [What git worktrees don't isolate](/blog/what-git-worktrees-dont-isolate.html): ports, databases and the stash
- [What ten worktrees cost](/blog/what-ten-git-worktrees-cost.html): disk space and install time

We make [Wisp Agents](/), which gives each agent's task a worktree and can remove it when the task is done. [How that works](/docs/guides/run/worktrees-and-shipping/).

*We ran everything here on macOS with git 2.56.1. An AI agent ran the experiments and drafted this post.*
