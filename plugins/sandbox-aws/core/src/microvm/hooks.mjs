// What a wisp sandbox's MicroVM image runs (ADR-0254). Lambda snapshots it once /ready says so, and every sandbox
// resumes from there. So nothing that must be a sandbox's own is in the snapshot: wisp ran once to have its files in
// memory, and was stopped and its home emptied; /run starts it for real, with that sandbox's claim and deadline.
import { spawn } from 'node:child_process'
import { readdirSync, rmSync } from 'node:fs'
import http from 'node:http'

const PORT = '8080'
const HOME = '/home/wisp'

const start = env =>
  spawn('/usr/local/bin/wisp-sandbox-entry', [], { stdio: 'inherit', env: { ...process.env, WISP_PORT: PORT, ...env } })

const health = () =>
  new Promise(done => {
    const q = http.get({ host: '127.0.0.1', port: PORT, path: '/api/health', timeout: 1000 }, r => {
      r.resume()
      done(r.statusCode === 200)
    })
    q.on('timeout', () => q.destroy())
    q.on('error', () => done(false))
  })

const up = async child => {
  while (child.exitCode === null && child.signalCode === null) {
    if (await health()) return true
    await new Promise(r => setTimeout(r, 20))
  }
  return false
}

const warm = async () => {
  const child = start({ WISP_SANDBOX_CLAIM: `sha256:${'0'.repeat(64)}` })
  const ok = await up(child)
  if (child.exitCode === null) {
    const gone = new Promise(r => child.once('exit', r))
    child.kill('SIGTERM')
    await gone
  }
  for (const f of readdirSync(HOME)) rmSync(`${HOME}/${f}`, { recursive: true, force: true })
  if (!ok) throw new Error('wisp did not start')
}

let ready = false
let wisp
warm().then(
  () => (ready = true),
  e => {
    console.error(e.message)
    process.exit(1)
  },
)

const body = async q => {
  let s = ''
  for await (const c of q) s += c
  return s ? JSON.parse(s) : {}
}

http
  .createServer(async (q, r) => {
    const hook = q.url.split('/').pop()
    let status = 200
    try {
      if (hook === 'ready' || hook === 'validate') status = ready ? 200 : 503
      else if (hook === 'run') {
        const env = JSON.parse((await body(q)).runHookPayload)
        // once: the agents in the sandbox reach this port too
        if (wisp) status = 409
        else {
          wisp = start(env)
          wisp.once('exit', code => process.exit(code ?? 1))
          status = (await up(wisp)) ? 200 : 500
        }
      }
    } catch (e) {
      console.error(e.message)
      status = 500
    }
    r.statusCode = status
    r.end()
  })
  .listen(9000)
