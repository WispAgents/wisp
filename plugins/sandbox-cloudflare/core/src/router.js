// wisp-sandbox-router: the Worker wisp uploads to the user's own Cloudflare account (ADR-0192 §6.2). Each sandbox is
// one WispBox Durable Object, named by its id, holding one container. Two kinds of request reach it:
//
//   /sb/<id>/...   the sandbox's own traffic, passed to its container's wisp unchanged (minus the prefix). The box's
//                  bearer, given in its claim, is the lock; nothing here reads or keeps it.
//   /_wisp/...     the host's control calls (create, remove, list, state), only with WISP_ROUTER_SECRET as bearer.
//
// Control goes to the Durable Objects by RPC, never through their fetch: a sandbox's traffic can't reach it.
import { DurableObject } from "cloudflare:workers";

const PORT = 4477;
// a container keeps running this long after its object goes quiet; the deadline alarm ends it sooner
const IDLE_MS = 6 * 60 * 60 * 1000;
const TICK_MS = 5 * 60 * 1000;
const ID = /^[a-z0-9]{1,40}$/;

function json(v, status = 200) {
  return new Response(JSON.stringify(v), { status, headers: { "content-type": "application/json" } });
}

// constant time: the secret is never compared byte by byte with an early exit
function same(a, b) {
  const x = new TextEncoder().encode(a);
  const y = new TextEncoder().encode(b);
  let d = x.length ^ y.length;
  for (let i = 0; i < Math.max(x.length, y.length); i++) d |= (x[i] ?? 0) ^ (y[i] ?? 0);
  return d === 0;
}

export class WispBox extends DurableObject {
  async start(spec) {
    const c = this.ctx.container;
    if (!c.running) {
      c.start({ env: spec.env, enableInternet: true });
      await c.setInactivityTimeout(IDLE_MS);
    }
    await this.ctx.storage.put("meta", { id: spec.id, host: spec.host, name: spec.name, deadline: spec.deadline, since: Date.now() });
    await this.ctx.storage.setAlarm(Math.min(spec.deadline || Date.now() + IDLE_MS, Date.now() + TICK_MS));
    return { running: c.running };
  }

  async state() {
    const meta = (await this.ctx.storage.get("meta")) ?? null;
    return { known: meta !== null, running: this.ctx.container.running, meta };
  }

  async stop() {
    if (this.ctx.container.running) await this.ctx.container.destroy("removed by wisp");
    await this.ctx.storage.deleteAlarm();
    await this.ctx.storage.deleteAll();
    return { running: false };
  }

  async alarm() {
    const meta = await this.ctx.storage.get("meta");
    if (!meta) return;
    if (meta.deadline && Date.now() >= meta.deadline) {
      // past its deadline: ended here, even with this computer off
      await this.stop();
      await this.env.LIST.get(this.env.LIST.idFromName("all")).drop(meta.id);
      return;
    }
    await this.ctx.storage.setAlarm(Math.min(meta.deadline || Date.now() + TICK_MS, Date.now() + TICK_MS));
  }

  async fetch(req) {
    if (!this.ctx.container.running) return json({ error: "this sandbox isn't running" }, 503);
    const url = new URL(req.url);
    return this.ctx.container.getTcpPort(PORT).fetch(`http://container${url.pathname}${url.search}`, req);
  }
}

// which sandboxes exist (Durable Objects can't be listed)
export class WispList extends DurableObject {
  async add(id, meta) {
    await this.ctx.storage.put(`sb:${id}`, meta);
  }
  async drop(id) {
    await this.ctx.storage.delete(`sb:${id}`);
  }
  async all() {
    const m = await this.ctx.storage.list({ prefix: "sb:" });
    return [...m].map(([k, v]) => ({ id: k.slice(3), ...v }));
  }
}

async function control(req, env, op) {
  const box = (id) => env.BOX.get(env.BOX.idFromName(id));
  const list = env.LIST.get(env.LIST.idFromName("all"));
  if (op === "create" && req.method === "POST") {
    const b = await req.json();
    if (!ID.test(b.id ?? "")) return json({ error: "bad id" }, 400);
    const meta = { host: String(b.host ?? ""), name: String(b.name ?? "").slice(0, 60), deadline: Number(b.deadline) || 0 };
    await list.add(b.id, meta);
    return json(await box(b.id).start({ ...meta, id: b.id, env: b.env ?? {} }));
  }
  if (op === "remove" && req.method === "POST") {
    const b = await req.json();
    if (!ID.test(b.id ?? "")) return json({ error: "bad id" }, 400);
    await box(b.id).stop();
    await list.drop(b.id);
    return json({ removed: b.id });
  }
  if (op === "list" && req.method === "GET") {
    const all = await list.all();
    const out = [];
    for (const s of all) out.push({ ...s, running: (await box(s.id).state()).running });
    return json({ sandboxes: out });
  }
  if (op.startsWith("state/") && req.method === "GET") {
    const id = op.slice(6);
    if (!ID.test(id)) return json({ error: "bad id" }, 400);
    return json(await box(id).state());
  }
  return json({ error: "no such call" }, 404);
}

export default {
  async fetch(req, env) {
    const url = new URL(req.url);
    const sb = /^\/sb\/([a-z0-9]{1,40})(\/.*)?$/.exec(url.pathname);
    if (sb) {
      const inner = new URL(req.url);
      inner.pathname = sb[2] ?? "/";
      return env.BOX.get(env.BOX.idFromName(sb[1])).fetch(new Request(inner, req));
    }
    if (url.pathname.startsWith("/_wisp/")) {
      const auth = req.headers.get("authorization") ?? "";
      if (!env.WISP_ROUTER_SECRET || !same(auth, `Bearer ${env.WISP_ROUTER_SECRET}`)) return json({ error: "unauthorized" }, 401);
      return control(req, env, url.pathname.slice(7));
    }
    return json({ error: "not found" }, 404);
  },
};
