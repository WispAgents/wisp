# sandbox-bench

How long a sandbox takes, from Send to the agent's first answer, on a real wisp and a real provider (ADR-0252).

```sh
node spikes/sandbox-bench/bench.mjs --url http://127.0.0.1:4810 --home ~/.wisp-dev --cwd ~/code/app   # the grid, 3 runs
node spikes/sandbox-bench/bench.mjs … --dest my-aws --save aws                                       # a destination, kept
node spikes/sandbox-bench/bench.mjs … --against grid-before                                          # exit 1 when slower
```

It starts real sandboxes, one after another, with one short turn each (haiku by default), and deletes them. The wisp at
`--url` has to be signed in to the grid, or have the destination set up. A dev wisp's home may have crew agents: they
check in while it runs.

| column | from | to |
|---|---|---|
| make | Send | the provider made the box |
| wake | | its wisp answers and the link is up |
| copy | | the project is in it |
| start | | the task exists there |
| ready | Send | the task exists there |
| reply | Send | the first turn's answer |

`results/` holds the saved runs. The grid's box runs the wisp of its last deploy, so a change inside the box shows only
after one; a change on this side shows at once. A step is slower than its baseline when it is both 1.25× and 750 ms over.
