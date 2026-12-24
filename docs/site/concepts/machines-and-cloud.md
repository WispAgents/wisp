---
title: Machines and Wisp Agents Cloud
description: Run tasks on your other computers and on a server, and reach your Wisp Agents from anywhere.
sidebar:
  order: 7
---

Every computer that runs Wisp Agents is a **machine**. Your Wisp Agents can run tasks on the others, and they all show in one
list.

## Ways to reach a machine

| How | When |
| --- | --- |
| **Wisp Agents Cloud (the grid)** | Each computer signs in to the grid. No SSH, no open ports: the grid connects them. |
| **SSH** | A computer you can already `ssh` to. Wisp Agents runs over that connection. |
| **Local** | This computer. |

Add one in the app (Settings → Computers → **Add a computer**), or declare it:

```yaml
machines:
  studio: { transport: ssh, address: me@studio.local }
```

Then pick it under New task, or from a terminal:

```sh
wisp "run the full test suite" --on studio
wisp ls --on studio
```

## Wisp Agents Cloud

[grid.trywisp.dev](https://grid.trywisp.dev) gives you your own Wisp Agents on a server. Sign in with GitHub or Google and
your agents keep working after you close the laptop. Use it from the browser, from your phone, or as one more
machine in your app.

```sh
wisp cloud signin           # sign this computer in to wisp Cloud
wisp computer on            # put this computer on the grid, so your other wisps and your phone reach it
```

You can run your own grid on your server with `wisp grid serve` (see [Machines, the Grid and Wisp Agents Cloud](../../guides/run/machines/)).

## Pinning work to a machine

A crew member can be tied to a machine (`machine: studio`), so its jobs always run there, and a delegate can run on
another computer than its lead, on a copy of the lead's work.
