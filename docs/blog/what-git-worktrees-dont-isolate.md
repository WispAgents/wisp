# What git worktrees don't isolate

Git worktrees are the usual answer to running several coding agents on one repo. Each agent gets its own folder and its own branch, so they can't overwrite each other's files.

That part works. The surprises come from everything that isn't a tracked file. We made a small Node repo with two worktrees, `a` and `b`, one per agent, and tried to make them collide. Here is what happened, with commands you can run yourself.

| | Isolated by a worktree? | What went wrong |
|---|---|---|
| Tracked files, branch, index | Yes | Nothing |
| Ignored files such as `.env` | Not copied | The app starts without its settings |
| Ports | No | `b` tested `a`'s code |
| Databases | No | `a`'s migration broke `b` |
| `git stash` | No | `b` took `a`'s unfinished work |
| Git config, hooks and tags | No | A change in one applies to all |
| Meaning | No | A clean merge printed $500.00 for a $5.00 order |

## Ignored files don't come along

A new worktree is a fresh checkout, so it holds tracked files only.

```sh
git worktree add -b a ../a
ls ../a/.env
# ls: ../a/.env: No such file or directory
```

The same goes for `node_modules`. An agent that finds no `.env` may invent one, or skip the tests that need it. Claude Code copies the ignored files you list in a [`.worktreeinclude` file](https://code.claude.com/docs/en/worktrees) when it creates the worktree. If you create worktrees yourself, copy them in the same script.

Copying has a catch, though: every worktree now has the *same* port and the *same* database address. That causes the next two problems.

## Two agents, one port

We started the server in `a`, then in `b`. The second one failed:

```text
Error: listen EADDRINUSE: address already in use 127.0.0.1:38917
```

An error is the good case. The bad one is what came next. We asked that address for a page from `b`, and the server in `a` answered:

```sh
cd ../b && curl 127.0.0.1:38917
# /private/tmp/wtlab/a
```

An agent that misses the error in its logs will test the other agent's code and report that its own change works.

## Two agents, one database

Both worktrees pointed at one SQLite file. The agent in `a` renamed a column, as its task asked. Nothing changed in `b`, and its query stopped working:

```text
a: alter table users rename column name to full_name  -> ok
b: select name from users                             -> no such column: name
```

The agent in `b` now sees a failure it didn't cause. It may well "fix" it, in code that was right.

## The stash is shared

This one surprised us most. A worktree has its own index, but `git stash` keeps one list for the whole repository.

```sh
cd ../a && git stash        # a puts its unfinished work aside
cd ../b && git stash pop    # b meant to get its own back
```

The pop succeeded. `a`'s unfinished change was now in `b`'s files, and the stash list was empty, so `a` had nothing to go back to. Git gave no warning, because nothing was wrong as far as it could tell.

Tell your agents not to use `git stash`. A temporary commit on their own branch does the same job and stays there.

Config, hooks and tags are shared too. We set a config value in `a` and read it from `b`. A pre-commit hook added from `a` ran on `b`'s commits. Git can keep some config per worktree with [`extensions.worktreeConfig`](https://git-scm.com/docs/git-worktree#_configuration_file), but you have to turn it on.

## A clean merge can still be wrong

Agent `a` changed `total()` to return cents instead of dollars, and updated its test. Agent `b` wrote a receipt that calls `total()` and expects dollars. Each branch passed its own tests. They touched different files, so git merged both without a conflict.

```text
price ok
AssertionError: '$500.00' == '$5.00'
```

No worktree can prevent this. Only running the tests on the merged result catches it.

## What to do about it

**Give each worktree its own port and database.** Work them out from the folder's path, so nobody has to hand them out:

```sh
# env.sh: source this before starting anything
root=$(git rev-parse --show-toplevel)
n=$(printf %s "$root" | cksum | cut -d' ' -f1)
export PORT=$((20000 + n % 10000))
export DATABASE_URL="file:$root/dev.db"
```

With this, `a` got port 26524 and `b` got 29327, and each server answered with its own code. Two paths can still land on the same number, so make your server stop when its port is taken instead of quietly picking another. For Postgres or MySQL, put `n` in the database name.

**Say it in the agents' instructions.** Three lines in `AGENTS.md` or `CLAUDE.md` cover most of it:

```text
- Source env.sh before you start the app or run tests.
- Never use git stash. Make a temporary commit on your branch.
- Don't change git config or hooks.
```

**Test the merge, not only the branch.** Bring the latest main into the branch and run the tests again before you merge. On GitHub, requiring branches to be up to date, or a merge queue, does this for you.

**Use containers when the work is riskier.** If agents run migrations, install system packages or run code you don't trust, a folder isn't enough of a wall.

## Where Wisp Agents fits

We make [Wisp Agents](/), an open source tool that runs each coding agent's task in its own worktree. A project can list the ignored files to copy in and the commands to run in every new worktree:

```yaml
projects:
  api:
    path: https://github.com/acme/api
    setup: ["npm ci"]
    worktree:
      include: [".env"]
```

It doesn't hand out ports or databases, so you still need something like `env.sh` above. [Worktrees and shipping](/docs/guides/run/worktrees-and-shipping/) has the rest.

Next: [what `git worktree remove` deletes without asking](/blog/git-worktree-remove-deletes-files.html), and [what ten worktrees cost](/blog/what-ten-git-worktrees-cost.html).

*We ran everything here on macOS with git 2.56.1 and Node 25.8.1. An AI agent ran the experiments and drafted this post.*
