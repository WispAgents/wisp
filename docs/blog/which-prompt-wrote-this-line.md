# Which prompt wrote this line?

`git blame` answers "who changed this, and in which commit?" When a coding agent wrote the line, you want something else: what was it asked to do? We put that answer in the usual places in git, then did what many teams do next: squash and merge.

None of them survived it by itself.

| Where the prompt is kept | On the branch | After a squash merge |
|---|---|---|
| One commit per task | Works | Lost: every line points at one commit |
| A trailer in the commit message | Works | Unreadable as a trailer, unless you add it again |
| `git notes` | Works | Lost, and not pushed by default |
| The pull request (not part of git, so not in our test) | Works | Works, through the number GitHub puts in the commit title |

## Before the merge, all is well

We made a branch with two commits, one per task, and recorded the task in each message:

```text
log failures

Task: 42
Prompt: log every failed call
```

`git blame` pointed each line at its own commit, and git could read the task back:

```sh
git log -1 --format='%(trailers:key=Task)'
# Task: 42
```

## Then we squashed it

Two lines from two prompts now had the same author, date and commit:

```text
b24971f8 1) a1
b24971f8 2) b1
```

Git's own squash message does copy the old messages in. But it indents them, so they no longer count as trailers, and the same command prints nothing. The words are there for a person to read. A script gets no answer.

## Notes are worse than they look

`git notes` seems made for this: it attaches text to a commit without changing it. Two things went wrong.

We pushed the branch, and the note stayed behind. Notes live under their own ref, and you have to push it by name:

```sh
git push origin 'refs/notes/*'
```

Then we reworded the commit with `git commit --amend`. That makes a new commit, and the note stayed with the old one:

```text
error: no note found for object 8a0535500fe5f12b5376545ebbb293799a6de776
```

Git can carry notes across an amend or a rebase if you set `notes.rewriteRef`. A squash on GitHub makes a brand-new commit that knows nothing about them.

## What does work

**Put the trailers back in the squash message.** They have to be the last paragraph, with no indent:

```text
Retry fixes (#7)

Task: 41
Task: 42
```

Now git finds them again, and so does a search:

```sh
git log --oneline --grep='^Task: 42' main
# da4959e Retry fixes (#7)
```

You still can't tell which of the two tasks wrote a given line. For that, keep to **one task per pull request**. Then one squashed commit means one task, and blame is exact again.

**Let the pull request hold the story.** GitHub puts its number in the squash commit's title. From a line you get the commit, from the commit the pull request, and from there the prompt, if somebody pasted it in:

```sh
git log -1 --format=%s "$(git blame -L 42,42 --porcelain src/login.ts | head -1 | cut -d' ' -f1)"
```

**Keep the prompt in the repo** if the answer must outlive your host. A short file per task, committed with the code, goes wherever the clone goes. Remove keys and private paths first: a prompt often holds more than you'd put in a commit.

## What we do

We make [Wisp Agents](/), so we've had to solve this for ourselves. It remembers which task opened which pull request, so a line in a squashed commit leads back to its task:

```sh
wisp blame src/auth/login.ts:42
```

It prints what was asked and the pull request it came from. It only knows about tasks you ran with it, or [sessions you brought in](/docs/guides/track/track-agent-work/). For everything else, one task per pull request and a trailer will take you most of the way, with nothing to install.

*We ran the git examples on macOS with git 2.56.1. An AI agent ran the experiments and drafted this post.*
