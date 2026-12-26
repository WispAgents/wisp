// What a wisp sandbox's MicroVM image runs (ADR-0254). Lambda snapshots it once /ready says so, and every sandbox
// resumes from there. So nothing that must be a sandbox's own is in the snapshot: wisp ran once to have its files in
// memory, and was stopped and its home emptied; /run starts it for real, with that sandbox's claim and deadline.
import { execFileSync, spawn } from 'node:child_process'
import { mkdirSync, readdirSync, rmSync, statSync, utimesSync, writeFileSync } from 'node:fs'
import http from 'node:http'
import { totalmem } from 'node:os'

const PORT = '8080'
const HOME = '/home/wisp'

const HOT = '/mnt/wisp-hot'

// what a task's first minute runs: git as wisp uses it to bring the project, and the agents most use
const FIRST = `cd "$(mktemp -d)" && git init -q a && cd a && echo a >a && git add a &&
git -c user.name=a -c user.email=a@a commit -qm a && git bundle create -q ../b HEAD && git clone -q ../b ../c 2>/dev/null
git fetch -q ../b HEAD; git worktree add -q ../d; git status --short; git diff HEAD; git log -1; tar cf - a | tar tf -
for c in claude codex opencode gh; do timeout 60 $c --version; done; rm -rf "$OLDPWD"`

const start = (env, args = []) =>
  spawn('/usr/local/bin/wisp-sandbox-entry', args, { stdio: 'inherit', env: { ...process.env, WISP_PORT: PORT, ...env } })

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

// A resumed sandbox has its memory at once but reads its disk at about 15 MB/s, and the snapshot drops the page cache.
// So every program file read since `mark` moves to memory, each bound over its own path; the smallest first, up to a
// fifth of what the MicroVM can grow to.
const hold = mark => {
  const found = execFileSync('find', ['/usr', '/opt', '/bin', '/lib', '-xdev', '-type', 'f', '-size', '+0', '-anewer', mark, '-print0'], {
    encoding: 'utf8',
    maxBuffer: 1 << 26,
  })
  const files = found
    .split('\0')
    .filter(Boolean)
    .map(path => ({ path, size: statSync(path).size }))
    .sort((a, b) => a.size - b.size)
  mkdirSync(HOT, { recursive: true })
  execFileSync('mount', ['-t', 'tmpfs', '-o', 'mode=0700,size=50%', 'tmpfs', HOT])
  let left = totalmem() / 5
  let n = 0
  for (const { path, size } of files) {
    if ((left -= size) < 0) break
    execFileSync('cp', ['-p', path, `${HOT}/${++n}`])
    execFileSync('mount', ['--bind', `${HOT}/${n}`, path])
  }
  console.log(`wisp: ${n} of ${files.length} files in memory`)
}

const warm = async () => {
  const mark = '/tmp/wisp-mark'
  writeFileSync(mark, '')
  // from just before this process: a file's read time is written once a day, and node and the shell were read already
  const began = Date.now() / 1000 - process.uptime() - 5
  utimesSync(mark, began, began)
  await new Promise(r => start({}, ['bash', '-c', FIRST]).once('exit', r))
  const child = start({ WISP_SANDBOX_CLAIM: `sha256:${'0'.repeat(64)}` })
  const ok = await up(child)
  if (child.exitCode === null) {
    const gone = new Promise(r => child.once('exit', r))
    child.kill('SIGTERM')
    await gone
  }
  for (const f of readdirSync(HOME)) rmSync(`${HOME}/${f}`, { recursive: true, force: true })
  if (!ok) throw new Error('wisp did not start')
  try {
    hold(mark)
  } catch (e) {
    console.error(`wisp: its files stay on disk: ${e.message}`)
  }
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
