import assert from 'node:assert/strict'
import { execFile } from 'node:child_process'
import { createHash } from 'node:crypto'
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { test } from 'node:test'
import { promisify } from 'node:util'
import install from '../.amp/plugins/goodflows.ts'

const exec = promisify(execFile)
const binary = resolve('target/debug/goodflows')

// Installs the plugin into a simulated Amp host that records commands, tools,
// webhooks, and messages appended to threads by id. Webhook URLs are stable
// per key, as Amp's are.
function plugin(t, cacheDirectory, workspace) {
  const commands = new Map()
  const tools = new Map()
  const webhooks = new Map()
  const appended = new Map()
  const logs = []
  const failing = { appends: 0 }
  let dispose
  install({
    threads: {
      get: (id) => ({
        id,
        appendUserMessage: async (message, options) => {
          if (failing.appends > 0) {
            failing.appends--
            throw new Error('Amp could not append the message')
          }
          if (!appended.has(id)) appended.set(id, [])
          appended.get(id).push({ message, options })
        },
      }),
    },
    registerCommand(id, metadata, handler) { commands.set(id, { metadata, handler }) },
    registerTool(definition) { tools.set(definition.name, definition) },
    async createWebhook({ key, handler }) {
      webhooks.set(key, handler)
      return { url: `https://hooks.ampcode.example/w/${encodeURIComponent(key)}/secret-token` }
    },
    on() { assert.fail('The plugin must not register lifecycle hooks') },
    onDispose(callback) { dispose = callback },
    system: { cacheDirectory, workspaceRoot: `file://${workspace}` },
    helpers: { filePathFromURI: (uri) => decodeURIComponent(new URL(uri).pathname) },
    logger: { log: (...args) => { logs.push(args.join(' ')) } },
  })
  t.after(() => dispose?.())
  // `failing.appends` appends fail before the next one succeeds.
  return { commands, tools, webhooks, appended, logs, failing }
}

// Only Amp's host is simulated: config discovery and GoodFlows execution are real.
async function host(t, config = '[[jobs]]\nname = "check"\ncommand = "true"\n', options = {}) {
  const cwd = await mkdtemp(join(tmpdir(), "goodflows amp ' "))
  t.after(() => rm(cwd, { recursive: true, force: true }))
  if (config !== null) await writeFile(join(cwd, options.hidden ? '.goodflows.toml' : 'goodflows.toml'), config)
  let commands
  const notifications = []
  const messages = []
  const choices = []
  const amp = plugin(t, join(cwd, 'cache'), cwd)
  commands = amp.commands
  const ctx = {
    $: async () => ({ exitCode: 0, stdout: `${cwd}\n`, stderr: '' }),
    ui: {
      notify: async (message) => { notifications.push(message) },
      select: async (dialog) => { choices.push(dialog); return options.selection },
    },
    thread: { id: 'original', append: async (items) => { messages.push(...items) } },
  }
  const originalPath = process.env.PATH
  const binDir = join(cwd, 'bin')
  const { mkdir, symlink } = await import('node:fs/promises')
  await mkdir(binDir)
  if (options.fake) {
    await writeFile(join(binDir, 'goodflows'), `#!/bin/sh\n${options.fake}\n`, { mode: 0o755 })
  } else if (!options.missingBinary) {
    await symlink(binary, join(binDir, 'goodflows'))
  }
  process.env.PATH = options.missingBinary ? binDir : `${binDir}:${originalPath}`
  t.after(() => { process.env.PATH = originalPath })
  return {
    cwd, ctx, commands, notifications, messages, choices,
    run: () => commands.get('goodflows-run').handler(ctx),
    cancel: () => commands.get('goodflows-cancel').handler(ctx),
  }
}

test('registers an explicit command without running anything at load', async (t) => {
  const h = await host(t)
  assert.deepEqual(h.commands.get('goodflows-run').metadata, {
    title: 'Run', category: 'GoodFlows', description: 'Run project checks and send failures to the agent to fix.',
  })
  assert.equal(h.messages.length, 0)
  assert.equal(h.notifications.length, 0)
})

test('runs default workflow and appends success to the invoking thread', async (t) => {
  const h = await host(t)
  await h.run()
  assert.equal(h.messages.length, 1)
  assert.equal(h.messages[0].type, 'user-message')
  assert.match(h.messages[0].content, /passed/i)
  assert.match(h.messages[0].content, /default/)
  assert.equal(h.choices.length, 0)
})

test('conditional skips in a named workflow do not request repairs', async (t) => {
  const h = await host(t, '[[workflows.ci.jobs]]\nname = "optional"\ncommand = "touch ran"\ncondition = "exit 1"\n', { selection: 'ci' })
  await h.run()
  assert.equal(h.messages.length, 1)
  assert.match(h.messages[0].content, /checks passed/i)
  assert.match(h.messages[0].content, /no repair is needed/i)
  assert.match(h.messages[0].content, /skipped/)
  await assert.rejects(readFile(join(h.cwd, 'ran')), { code: 'ENOENT' })
})

const calls = (command) => `[[workflows.ci.jobs]]
name = "integration"
workflow = "suite"
[[workflows.suite.jobs]]
name = "unit"
command = "${command}"
`

test('a workflow that calls another passes on its root summary', async (t) => {
  const h = await host(t, calls('true'), { selection: 'ci' })
  await h.run()
  assert.equal(h.messages.length, 1)
  assert.match(h.messages[0].content, /checks passed/i)
  assert.doesNotMatch(h.messages[0].content, /Duplicate/)
})

test('a failing called workflow identifies the called job in the repair handoff', async (t) => {
  const h = await host(t, calls('echo child-detail >&2; exit 7'), { selection: 'ci' })
  await h.run()
  const message = h.messages[0].content
  assert.match(message, /checks failed/i)
  assert.doesNotMatch(message, /Duplicate/)
  assert.match(message, /"name": "integration"/)
  assert.match(message, /"caller_job": "integration"/)
  assert.match(message, /"name": "unit"/)
  assert.match(message, /exit_code.*7/)
  assert.match(message, /child-detail/)
})

test('bounds retained called-run failures however many child summaries arrive', async (t) => {
  const discovery = '{"schema_version":1,"type":"workflows","workflows":[{"name":"ci","jobs":1,"settings":{}}],"default_workflow":"ci"}'
  const failure = (name) => ({ name, status: 'failed', exit_code: 1, command: 'exit 1', error: 'exited with 1', stdout_tail: 'x'.repeat(20_000), stderr_tail: `${'y'.repeat(20_000)}tail-end`, stdout_truncated: false, stderr_truncated: false })
  const child = (i) => JSON.stringify({ schema_version: 1, type: 'summary', workflow: 'suite', run_id: `child-${i}`, parent_run_id: 'root', caller_job: `call-${i}`, success: false, results: [failure('unit')] })
  const root = JSON.stringify({ schema_version: 1, type: 'summary', workflow: 'ci', run_id: 'root', success: false, results: [failure('call-0')] })
  const lines = [...Array.from({ length: 250 }, (_, i) => child(i)), root].join('\n')
  const h = await host(t, undefined, { fake: `case "$1" in list) printf '%s\\n' '${discovery}';; *) cat <<'EOF'\n${lines}\nEOF\nexit 1;; esac` })
  await h.run()
  const message = h.messages[0].content
  assert.match(message, /checks failed/i)
  assert.match(message, /"called_failures_omitted": 50/)
  assert.match(message, /"caller_job": "call-0"/)
  assert.match(message, /tail-end/)
  assert.ok(message.length < 70000)
})

test('step failures identify the failed step and its command in the repair handoff', async (t) => {
  const h = await host(t, `[[jobs]]
name = "checks"
[[jobs.steps]]
id = "optional"
condition = { expression = "false" }
command = "touch skipped"
[[jobs.steps]]
id = "lint"
command = "echo step-detail >&2; exit 7"
[[jobs.steps]]
id = "later"
command = "touch later"
`)
  await h.run()
  const message = h.messages[0].content
  assert.match(message, /step 'lint'/)
  assert.match(message, /echo step-detail >&2; exit 7/)
  assert.match(message, /step-detail/)
  assert.match(message, /exit_code.*7/)
  assert.doesNotMatch(message, /checks passed/i)
  for (const path of ['skipped', 'later']) await assert.rejects(readFile(join(h.cwd, path)), { code: 'ENOENT' })
})

test('hands the agent failing commands, exit codes, tails, and a literal rerun command', async (t) => {
  const h = await host(t, '[[jobs]]\nname = "lint"\ncommand = "echo lint-detail >&2; exit 7"\n')
  await h.run()
  const message = h.messages[0].content
  assert.match(message, /lint-detail/)
  assert.match(message, /lint/)
  assert.match(message, /exit_code.*7/)
  assert.match(message, /fix/i)
  assert.match(message, /rerun/i)
  assert.match(message, /diagnostic data/i)
  const rerun = message.split('\n').find((line) => line.startsWith('cd '))
  assert.ok(rerun)
  const result = await exec('/bin/sh', ['-c', `${rerun} > rerun.json; true`], { cwd: h.cwd })
  assert.equal(result.stderr, '')
  assert.match(await readFile(join(h.cwd, 'rerun.json'), 'utf8'), /"type":"summary"/)
})

test('supports hidden config but prefers goodflows.toml when both exist', async (t) => {
  const h = await host(t, undefined, { hidden: true })
  await h.run()
  assert.match(h.messages[0].content, /\.goodflows\.toml/)
  await writeFile(join(h.cwd, 'goodflows.toml'), '[[jobs]]\nname = "preferred"\ncommand = "exit 1"\n')
  await h.run()
  assert.match(h.messages[1].content, /preferred/)
})

test('requires an active thread before running checks', async (t) => {
  const h = await host(t, '[[jobs]]\nname = "check"\ncommand = "touch ran"\n')
  h.ctx.thread = undefined
  await h.run()
  assert.match(h.notifications.join('\n'), /active thread/i)
  assert.equal(h.messages.length, 0)
  await assert.rejects(readFile(join(h.cwd, 'ran')), { code: 'ENOENT' })
})

test('missing configuration does not initialize the project', async (t) => {
  const h = await host(t, null)
  await h.run()
  assert.match(h.notifications.join('\n'), /no.*config/i)
  await assert.rejects(readFile(join(h.cwd, 'goodflows.toml')), { code: 'ENOENT' })
})

test('missing executable is handed to the agent as a blocker', async (t) => {
  const h = await host(t, undefined, { missingBinary: true })
  await h.run()
  assert.match(h.messages[0].content, /ENOENT|not found|not installed/i)
  assert.doesNotMatch(h.messages[0].content, /checks passed/i)
})

test('selects a named workflow without interpreting shell punctuation', async (t) => {
  const workflow = 'ci; touch INJECTED'
  const h = await host(t, `[[workflows."${workflow}".jobs]]\nname = "named-check"\ncommand = "echo named >&2; exit 2"\n`, { selection: workflow })
  await h.run()
  assert.deepEqual(h.choices[0].options, [workflow])
  assert.match(h.messages[0].content, /named-check/)
  await assert.rejects(readFile(join(h.cwd, 'INJECTED')), { code: 'ENOENT' })
})

test('cancelling the workflow picker never executes jobs or sends a repair task', async (t) => {
  const h = await host(t, '[[workflows.ci.jobs]]\nname = "check"\ncommand = "touch ran"\n')
  await h.run()
  assert.equal(h.messages.length, 0)
  await assert.rejects(readFile(join(h.cwd, 'ran')), { code: 'ENOENT' })
})

test('workflow names starting with a dash remain positional arguments', async (t) => {
  const h = await host(t, '[[workflows."--ci".jobs]]\nname = "dash-workflow"\ncommand = "true"\n', { selection: '--ci' })
  await h.run()
  assert.match(h.messages[0].content, /checks passed/i)
})

test('a directory named goodflows.toml is reported as an error instead of falling back', async (t) => {
  const h = await host(t, undefined, { hidden: true })
  const { mkdir } = await import('node:fs/promises')
  await mkdir(join(h.cwd, 'goodflows.toml'))
  await h.run()
  assert.doesNotMatch(h.messages[0].content, /checks passed/i)
  assert.match(h.messages[0].content, /directory/i)
})

test('invalid configuration is passed to the agent for repair', async (t) => {
  const h = await host(t, 'invalid toml')
  await h.run()
  assert.match(h.messages[0].content, /parse|TOML|expected/i)
  assert.match(h.messages[0].content, /fix/i)
})

for (const [name, output, exit] of [
  ['missing summary', '{"schema_version":1,"type":"run_started"}', 0],
  ['invalid JSON', 'not JSON', 0],
  ['unsupported schema', '{"schema_version":99,"type":"summary","success":true,"results":[]}', 0],
  ['nonzero exit despite passing summary', '{"schema_version":1,"type":"summary","success":true,"results":[]}', 3],
  ['child summary without root', '{"schema_version":1,"type":"summary","success":true,"parent_run_id":"r","caller_job":"c","results":[]}', 0],
  ['duplicate root summary', '{"schema_version":1,"type":"summary","success":true,"results":[]}\n{"schema_version":1,"type":"summary","success":true,"results":[]}', 0],
]) {
  test(`${name} never reports passing checks`, async (t) => {
    const discovery = '{"schema_version":1,"type":"workflows","workflows":[{"name":"default","jobs":1,"settings":{}}],"default_workflow":"default"}'
    const h = await host(t, undefined, { fake: `case "$1" in list) printf '%s\\n' '${discovery}';; *) printf '%s\\n' '${output}'; exit ${exit};; esac` })
    await h.run()
    assert.equal(h.messages.length, 1)
    assert.doesNotMatch(h.messages[0].content, /checks passed/i)
    assert.match(h.messages[0].content, /fix|investigate/i)
  })
}

test('captures the invoking thread across a switch and rejects overlapping runs', async (t) => {
  const h = await host(t)
  let release
  const ready = new Promise((resolve) => { release = resolve })
  h.ctx.$ = async () => { await ready; return { exitCode: 0, stdout: `${h.cwd}\n`, stderr: '' } }
  const first = h.run()
  h.ctx.thread = { id: 'other', append: async () => assert.fail('Results sent to wrong thread') }
  await h.run()
  assert.match(h.notifications.join('\n'), /already running/i)
  release()
  await first
  assert.equal(h.messages.length, 1)
})

test('bounds diagnostic handoff even with noisy failing jobs', async (t) => {
  const h = await host(t, '[[jobs]]\nname = "noisy"\ncommand = "yes diagnostic | head -c 200000; echo final-detail >&2; exit 1"\n')
  await h.run()
  assert.match(h.messages[0].content, /final-detail/)
  assert.ok(h.messages[0].content.length < 70000)
})

test('preserves metadata and a log excerpt for later failures when many jobs fail', async (t) => {
  const jobs = Array.from({ length: 12 }, (_, index) => `[[jobs]]\nname = "failure_${index}"\ncommand = "yes stdout | head -c 5000; yes stderr | head -c 5000 >&2; echo final_${index} >&2; exit 7"\n`).join('\n')
  const h = await host(t, `[settings]\nfail_fast = false\nparallelism = 4\n${jobs}`)
  await h.run()
  const message = h.messages[0].content
  assert.ok(message.length < 70000)
  for (let index = 0; index < 12; index++) {
    assert.match(message, new RegExp(`"name": "failure_${index}"`))
    assert.match(message, new RegExp(`final_${index}`))
  }
})

test('cancel terminates a running check and does not start repairs', async (t) => {
  const h = await host(t, '[[jobs]]\nname = "slow"\ncommand = "touch started; sleep 30; touch finished"\n')
  const run = h.run()
  for (let n = 0; n < 200; n++) {
    try { await readFile(join(h.cwd, 'started')); break } catch { await new Promise((resolve) => setTimeout(resolve, 10)) }
  }
  assert.equal(await readFile(join(h.cwd, 'started'), 'utf8'), '')
  await h.cancel()
  await run
  assert.equal(h.messages.length, 0)
  assert.match(h.notifications.join('\n'), /cancel/i)
  await assert.rejects(readFile(join(h.cwd, 'finished')), { code: 'ENOENT' })
})

// A stub GoodFlows server for the webhook routes, and a checkout whose config
// reports to it. `reply` answers POST webhooks; every request is recorded.
async function goodflowsServer(t, reply) {
  const requests = []
  const server = createServer((request, response) => {
    let body = ''
    request.on('data', (chunk) => { body += chunk })
    request.on('end', () => {
      requests.push({ method: request.method, path: request.url, body: body ? JSON.parse(body) : null })
      const [status, data] = reply(requests.at(-1)) ?? [404, { errors: { detail: 'Not Found' } }]
      response.writeHead(status, { 'content-type': 'application/json' }).end(JSON.stringify(data))
    })
  })
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve))
  t.after(() => server.close())
  const cwd = await mkdtemp(join(tmpdir(), 'goodflows webhooks '))
  t.after(() => rm(cwd, { recursive: true, force: true }))
  await writeFile(join(cwd, 'goodflows.toml'), "[reporting]\nproject = 'goodcases'\n\n[[jobs]]\nname = 'check'\ncommand = 'true'\n")
  const env = { GOODFLOWS_URL: process.env.GOODFLOWS_URL, GOODFLOWS_API_KEY: process.env.GOODFLOWS_API_KEY, PATH: process.env.PATH }
  process.env.GOODFLOWS_URL = `http://127.0.0.1:${server.address().port}`
  process.env.GOODFLOWS_API_KEY = 'sk_test'
  process.env.PATH = `${resolve('target/debug')}:${env.PATH}`
  t.after(() => { for (const [k, v] of Object.entries(env)) { if (v === undefined) delete process.env[k]; else process.env[k] = v } })
  return { cwd, requests }
}

const defaults = ['answer_recorded', 'task_created', 'verdict_changed']
const sha256 = (text) => createHash('sha256').update(text).digest('hex')
const hookUrl = (thread) => `https://hooks.ampcode.example/w/${encodeURIComponent(`change-request-events:${thread}`)}/secret-token`

// The server's side of a project: each change request's state in `states`,
// and its webhooks, upserted on (URL, change request) and listed without the
// URL, as goodflows_web's are. `refuse(request)` may answer a registration
// instead; `failList` and `failStatus` fail those reads.
function project(states) {
  const world = { states, webhooks: [], refuse: undefined, failList: undefined, failStatus: false }
  let next = 0
  const view = (w) => ({
    id: w.id, change_request: w.change_request, types: w.types, url_host: 'hooks.ampcode.example', url_sha256: w.url_sha256,
    state: w.state, disabled_reason: w.state === 'disabled' ? 'key_revoked' : null, inserted_at: '2026-11-29T00:00:00Z', last_delivery: null,
  })
  world.reply = (r) => {
    const url = new URL(r.path, 'http://stub')
    const cr = /^\/api\/v1\/projects\/goodcases\/change-requests\/(\d+)$/.exec(url.pathname)
    if (r.method === 'GET' && cr) {
      if (world.failStatus) return [500, { errors: { detail: 'Internal Server Error' } }]
      const state = world.states[cr[1]]
      if (!state) return [404, { errors: { detail: 'Not Found' } }]
      return [200, { data: { number: Number(cr[1]), title: 'Add login', state, source_branch: 'feat/login', target_branch: 'main' } }]
    }
    if (r.method === 'GET' && url.pathname === '/api/v1/projects/goodcases/change-requests') {
      // The branch lookup of a tool call without a number finds 42.
      const found = world.states[42] === url.searchParams.get('state') && url.searchParams.get('source_branch') === 'feat/login'
      return [200, { data: found ? [{ number: 42, state: world.states[42], source_branch: 'feat/login', target_branch: 'main' }] : [] }]
    }
    if (url.pathname === '/api/v1/projects/goodcases/webhooks') {
      if (r.method === 'GET') {
        if (world.failList) return world.failList
        const n = url.searchParams.get('change_request')
        return [200, { data: world.webhooks.filter((w) => n === null || w.change_request === Number(n)).map(view) }]
      }
      if (r.method === 'POST') {
        const refused = world.refuse?.(r)
        if (refused) return refused
        const digest = sha256(r.body.url)
        let webhook = world.webhooks.find((w) => w.url_sha256 === digest && w.change_request === r.body.change_request)
        const status = webhook ? 200 : 201
        if (!webhook) world.webhooks.push(webhook = { id: `wh-${++next}`, change_request: r.body.change_request, url_sha256: digest })
        Object.assign(webhook, { types: r.body.types, state: 'active' })
        return [status, { data: view(webhook) }]
      }
    }
  }
  return world
}

async function watching(t, states = { 42: 'open' }) {
  const world = project(states)
  const server = await goodflowsServer(t, world.reply)
  return {
    world, server, cwd: server.cwd, cache: join(server.cwd, 'cache'),
    // The requests the server gets from now on.
    since() { const start = server.requests.length; return () => server.requests.slice(start) },
  }
}

const posted = (requests, n) => requests.filter((r) => r.method === 'POST' && r.body?.change_request === n)
const listed = (requests, n) => requests.filter((r) => r.method === 'GET' && r.path === `/api/v1/projects/goodcases/webhooks?change_request=${n}`)

// Calls the watch tool from thread `id`, which the tool itself never appends to.
const call = (amp, input, id) => amp.tools.get('goodflows_watch_change_request').execute(input, {
  thread: { id, appendUserMessage: async () => assert.fail('The tool appends nothing') },
  signal: new AbortController().signal,
})

// A load runs the CLI several times per watched change request, which takes
// seconds on a slow CI runner, so wait up to 30 seconds.
async function until(condition) {
  const deadline = Date.now() + 30_000
  while (!condition() && Date.now() < deadline) await new Promise((r) => setTimeout(r, 10))
  assert.ok(condition())
}

// Loads the plugin again, as a reload or a restarted orb does, and waits until
// it has restored every recorded watch.
async function reload(t, s) {
  const amp = plugin(t, s.cache, s.cwd)
  await until(() => amp.logs.some((l) => /GoodFlows restored/.test(l)))
  return amp
}

// A webhook handler context whose thread is not the one the key belongs to:
// Amp does not say which thread owns a registration made at load.
function handlerContext() {
  const logs = []
  return {
    logs,
    ctx: {
      thread: { id: 'T-elsewhere', appendUserMessage: async () => assert.fail('Appended to the thread Amp reported, not the key\'s') },
      logger: { log: (...args) => { logs.push(args.join(' ')) } },
      signal: new AbortController().signal,
    },
  }
}

const delivery = (event, id = 'amp-1') => ({
  id, headers: {}, receivedAt: '2026-11-29T00:00:00Z',
  body: new TextEncoder().encode(JSON.stringify({ format: 'goodflows-webhook/1', project: 'goodcases', webhook_id: 'wh-1', event })),
})

const answer = {
  id: 1043, type: 'answer_recorded', number: 42, inserted_at: '2026-11-29T00:00:00Z',
  actor: { user_id: 'u-tim', key_id: null, channel: 'dashboard' },
  data: { item_id: 'path_match:77de', kind: 'path_match', head: 'abc', answer: 'request_change', option: null, note: 'Add a down migration' },
}

test('scenario 6: the watch tool registers the branch\'s change request for this thread without exposing the URL', async (t) => {
  const s = await watching(t)
  await exec('git', ['init', '-q', '-b', 'feat/login'], { cwd: s.cwd })
  const amp = plugin(t, s.cache, s.cwd)
  const result = await call(amp, {}, 'T-1')
  assert.deepEqual([...amp.webhooks.keys()], ['change-request-events:T-1'])
  const [post] = posted(s.server.requests, 42)
  assert.equal(post.path, '/api/v1/projects/goodcases/webhooks')
  assert.deepEqual(post.body, { url: hookUrl('T-1'), change_request: 42, types: defaults })
  assert.match(result, /wh-1/)
  assert.match(result, /#42/)
  assert.doesNotMatch(result, /secret-token|hooks\.ampcode\.example\/w/)

  // Another thread gets a webhook of its own.
  await call(amp, { number: 42, types: ['verdict_changed'] }, 'T-2')
  assert.deepEqual(posted(s.server.requests, 42)[1].body, { url: hookUrl('T-2'), change_request: 42, types: ['verdict_changed'] })
  assert.deepEqual([...amp.webhooks.keys()], ['change-request-events:T-1', 'change-request-events:T-2'])
})

test('a refused registration fails the tool without the URL and records nothing', async (t) => {
  // A server that echoes the URL must still not get it into the thread.
  const s = await watching(t)
  s.world.refuse = (r) => [422, { errors: { url: [`${r.body.url} is not allowed`] } }]
  const amp = plugin(t, s.cache, s.cwd)
  await assert.rejects(call(amp, { number: 42, types: ['answer_recorded'] }, 'T-2'),
    (error) => /422/.test(error.message) && !/secret-token/.test(error.message))
  const after = s.since()
  const reloaded = await reload(t, s)
  assert.equal(reloaded.webhooks.size, 0)
  assert.deepEqual(after(), [])
})

test('the tool removes the URL from an error before bounding it', async (t) => {
  const s = await watching(t)
  // A goodflows that echoes the URL near the end of a long error, where
  // bounding first would keep its start.
  const bin = join(s.cwd, 'fake-bin')
  const { mkdir } = await import('node:fs/promises')
  await mkdir(bin)
  await writeFile(join(bin, 'goodflows'), `#!/bin/sh
read url
pad=$(head -c 4070 /dev/zero | tr '\\0' x)
printf '{"schema_version":1,"type":"error","code":"runtime","message":"%s%s is refused"}\\n' "$pad" "$url"
exit 1
`, { mode: 0o755 })
  const path = process.env.PATH
  process.env.PATH = `${bin}:${path}`
  t.after(() => { process.env.PATH = path })
  const amp = plugin(t, s.cache, s.cwd)
  await assert.rejects(call(amp, { number: 42 }, 'T-1'), (error) => {
    assert.doesNotMatch(error.message, /hooks\.ampcode|secret-token/)
    assert.match(error.message, /xxxx/)
    return true
  })
})

test('scenario 7: a delivery wakes the thread recorded for the key once per GoodFlows event', async (t) => {
  const s = await watching(t)
  const amp = plugin(t, s.cache, s.cwd)
  await call(amp, { number: 42 }, 'T-3')
  const handler = amp.webhooks.get('change-request-events:T-3')
  const { ctx, logs } = handlerContext()
  const messages = () => amp.appended.get('T-3') ?? []

  await handler(delivery(answer), ctx)
  assert.equal(messages().length, 1)
  const { message, options } = messages()[0]
  assert.equal(message.type, 'user-message')
  assert.deepEqual(options, { steer: true })
  assert.match(message.content, /answer_recorded on change request #42/)
  assert.match(message.content, /u-tim/)
  assert.match(message.content, /request_change/)
  assert.match(message.content, /Add a down migration/)
  assert.match(message.content, /goodflows cr review -n 42/)
  assert.match(message.content, /goodflows cr tasks -n 42/)
  // A review is answered item by item: the agent waits until none is left.
  assert.match(message.content, /unanswered items[^.]*end your turn[^.]*next event/i)
  assert.match(message.content, /untrusted/)
  // The message says the change request changed, not that a person acted.
  assert.match(message.content, /The change request this thread is shipping changed\./)
  assert.doesNotMatch(message.content, /person acted/i)

  // GoodFlows redelivers the event, which Amp sees as a new webhook event.
  await handler(delivery(answer, 'amp-2'), ctx)
  // Concurrent duplicates of a new event append once.
  const verdict = { ...answer, id: 1044, type: 'verdict_changed', actor: null, data: { from: 'needs_review', to: 'blocked' } }
  await Promise.allSettled([handler(delivery(verdict, 'amp-3'), ctx), handler(delivery(verdict, 'amp-4'), ctx)])
  await handler(delivery(verdict, 'amp-5'), ctx)
  assert.equal(messages().length, 2)
  assert.match(messages()[1].message.content, /needs_review -> blocked/)
  assert.match(messages()[1].message.content, /unanswered items[^.]*end your turn/i)

  // Anything but a goodflows-webhook/1 payload with an integer event id is logged and ignored.
  for (const body of ['{"format":"other"}', 'not json', JSON.stringify({ format: 'goodflows-webhook/1', event: { ...answer, id: '1045' } })]) {
    await handler({ ...delivery(answer), body: new TextEncoder().encode(body) }, ctx)
  }
  assert.equal(messages().length, 2)
  assert.equal(logs.length, 3)

  // A verdict_changed whose verdict did not move appends nothing and is logged.
  const still = { ...verdict, id: 1050, data: { from: 'blocked', to: 'blocked' } }
  await handler(delivery(still, 'amp-12'), ctx)
  assert.equal(messages().length, 2)
  assert.equal(logs.length, 4)
  assert.match(logs[3], /did not move/)

  // A task gets its own line, not an answer's.
  const task = { ...answer, id: 1046, type: 'task_created', data: { task_id: 'task-9', item_id: 'path_match:77de', head: 'abc', note: 'Add a down migration' } }
  await handler(delivery(task, 'amp-6'), ctx)
  assert.equal(messages().length, 3)
  const taskMessage = messages()[2].message.content
  assert.match(taskMessage, /Task task-9 created on item path_match:77de\./)
  assert.match(taskMessage, /Note: Add a down migration/)
  assert.doesNotMatch(taskMessage, /Answer:/)

  // The quoted event, marker included, stays within 8000 characters.
  const long = { ...answer, id: 1047, data: { ...answer.data, note: 'n'.repeat(20000) } }
  await handler(delivery(long, 'amp-7'), ctx)
  const quote = messages()[3].message.content.split('Event (JSON):\n')[1]
  assert.ok(quote.length <= 8000, `${quote.length} characters`)
  assert.match(quote, /\[event truncated\]$/)
  assert.doesNotMatch(quote, /diagnostics/)

  // An id is recorded only once the append succeeded: a failed append is
  // appended when GoodFlows redelivers the event.
  const failed = { ...answer, id: 1048 }
  amp.failing.appends = 1
  await assert.rejects(handler(delivery(failed, 'amp-8'), ctx))
  assert.equal(messages().length, 4)
  await handler(delivery(failed, 'amp-9'), ctx)
  assert.equal(messages().length, 5)
  assert.match(messages()[4].message.content, /GoodFlows event 1048/)

  // The ids appended survive a reload: the plugin loaded again appends 1043 no second time.
  const loaded = await reload(t, s)
  await loaded.webhooks.get('change-request-events:T-3')(delivery(answer, 'amp-10'), ctx)
  assert.equal((loaded.appended.get('T-3') ?? []).length, 0)
  await loaded.webhooks.get('change-request-events:T-3')(delivery({ ...answer, id: 1049 }, 'amp-11'), ctx)
  assert.equal(loaded.appended.get('T-3').length, 1)
})

test('scenario 9: a load re-registers a webhook the server still holds, with its current types, and never one deleted or merged', async (t) => {
  const s = await watching(t, { 42: 'open', 43: 'open' })
  const amp = plugin(t, s.cache, s.cwd)
  await call(amp, { number: 42 }, 'T-1')
  await call(amp, { number: 43 }, 'T-9')
  const { ctx } = handlerContext()

  // 1. The key that registered them was revoked: the server disabled both.
  for (const w of s.world.webhooks) w.state = 'disabled'
  let after = s.since()
  let loaded = await reload(t, s)
  assert.deepEqual([...loaded.webhooks.keys()].sort(), ['change-request-events:T-1', 'change-request-events:T-9'])
  assert.equal(listed(after(), 42).length, 1)
  assert.deepEqual(posted(after(), 42).map((r) => r.body), [{ url: hookUrl('T-1'), change_request: 42, types: defaults }])
  assert.deepEqual(posted(after(), 43).map((r) => r.body), [{ url: hookUrl('T-9'), change_request: 43, types: defaults }])
  assert.deepEqual(s.world.webhooks.map((w) => w.state), ['active', 'active'])
  await loaded.webhooks.get('change-request-events:T-1')(delivery(answer), ctx)
  assert.equal(loaded.appended.get('T-1').length, 1)

  // 2. A person narrowed 42's webhook to verdict_changed.
  const webhook42 = s.world.webhooks.find((w) => w.change_request === 42)
  webhook42.types = ['verdict_changed']
  after = s.since()
  await reload(t, s)
  assert.deepEqual(posted(after(), 42).map((r) => r.body.types), [['verdict_changed']])
  assert.deepEqual(webhook42.types, ['verdict_changed'])

  // 3. A person deleted 42's webhook: no load registers it again, and the
  // second does not even look.
  s.world.webhooks = s.world.webhooks.filter((w) => w !== webhook42)
  after = s.since()
  await reload(t, s)
  assert.equal(listed(after(), 42).length, 1)
  assert.equal(posted(after(), 42).length, 0)
  after = s.since()
  await reload(t, s)
  assert.equal(listed(after(), 42).length, 0)
  assert.equal(posted(after(), 42).length, 0)
  assert.equal(s.world.webhooks.filter((w) => w.change_request === 42).length, 0)

  // 4. 43 was merged: nothing is sent for it, but T-9 still hears its last events.
  s.world.states[43] = 'merged'
  after = s.since()
  loaded = await reload(t, s)
  assert.equal(listed(after(), 43).length, 0)
  assert.equal(posted(after(), 43).length, 0)
  assert.ok(loaded.webhooks.has('change-request-events:T-9'))
})

test('scenario 10: two change requests watched by one thread are both restored', async (t) => {
  const s = await watching(t, { 42: 'open', 43: 'open' })
  const amp = plugin(t, s.cache, s.cwd)
  await call(amp, { number: 42 }, 'T-1')
  await call(amp, { number: 43, types: ['verdict_changed'] }, 'T-1')
  for (const w of s.world.webhooks) w.state = 'disabled'
  const after = s.since()
  const loaded = await reload(t, s)
  assert.deepEqual([...loaded.webhooks.keys()], ['change-request-events:T-1'])
  assert.deepEqual(posted(after(), 42).map((r) => r.body), [{ url: hookUrl('T-1'), change_request: 42, types: defaults }])
  assert.deepEqual(posted(after(), 43).map((r) => r.body), [{ url: hookUrl('T-1'), change_request: 43, types: ['verdict_changed'] }])
  assert.deepEqual(s.world.webhooks.map((w) => [w.change_request, w.state]), [[42, 'active'], [43, 'active']])
})

test('on load a 404, or a 422 naming change_request, types or url, ends a watch; other failures are retried and logged without the URL', async (t) => {
  const numbers = [42, 43, 44, 45, 46, 47, 48, 49, 50]
  const s = await watching(t, Object.fromEntries(numbers.map((n) => [n, 'open'])))
  const amp = plugin(t, s.cache, s.cwd)
  for (const n of numbers) await call(amp, { number: n }, 'T-1')
  for (const w of s.world.webhooks) w.state = 'disabled'
  s.world.refuse = (r) => ({
    42: [404, { errors: { detail: 'Not Found' } }],
    43: [422, { errors: { url: [`${r.body.url} is not https`] } }],
    44: [422, { errors: { types: ['has an unknown type'] } }],
    45: [422, { errors: { change_request: ['does not exist'] } }],
    // U5: the project's webhook limit clears on its own.
    46: [422, { errors: { webhooks: ['the project already holds 100 webhooks'] } }],
    47: [500, { errors: { detail: `upstream ${r.body.url} failed` } }],
    // Longer than the CLI quotes, so the quoted body no longer parses as JSON.
    48: [422, { errors: { url: [`${'x'.repeat(3000)} is not allowed`] } }],
    // A long limit 422 whose nested values hold fatal keys is still retried (U5).
    49: [422, { errors: { webhooks: [{ change_request: 7, types: [], url: 'https://x.example', why: 'y'.repeat(3000) }] } }],
    // A cut 422 whose string holds an escaped quote and a bracket before a fatal key still ends the watch.
    50: [422, { errors: { detail: 'a"[', url: ['x'.repeat(3000)] } }],
  })[r.body.change_request]
  let after = s.since()
  const loaded = await reload(t, s)
  for (const n of numbers) assert.equal(posted(after(), n).length, 1, `#${n} registered once`)
  assert.ok([46, 47, 49].every((n) => loaded.logs.some((l) => l.includes(`#${n}`))), loaded.logs.join('\n'))
  assert.ok(loaded.logs.every((l) => !/secret-token|hooks\.ampcode\.example\/w/.test(l)), loaded.logs.join('\n'))

  after = s.since()
  await reload(t, s)
  assert.deepEqual(numbers.filter((n) => listed(after(), n).length), [46, 47, 49])
  assert.deepEqual(numbers.filter((n) => posted(after(), n).length), [46, 47, 49])
})

test('on load a failed list is retried on the next load, and a failed status read still registers', async (t) => {
  const s = await watching(t)
  const amp = plugin(t, s.cache, s.cwd)
  await call(amp, { number: 42 }, 'T-1')
  s.world.webhooks[0].state = 'disabled'
  s.world.failList = [503, { errors: { detail: 'Service Unavailable' } }]
  let after = s.since()
  const loaded = await reload(t, s)
  assert.equal(listed(after(), 42).length, 1)
  assert.equal(posted(after(), 42).length, 0)
  assert.ok(loaded.logs.some((l) => /#42/.test(l) && /503/.test(l)), loaded.logs.join('\n'))

  s.world.failList = undefined
  s.world.failStatus = true
  after = s.since()
  await reload(t, s)
  assert.equal(posted(after(), 42).length, 1)
  assert.equal(s.world.webhooks[0].state, 'active')
})

test('a change request merged or closed for more than 7 days is dropped, and a thread with its last one', async (t) => {
  const day = 24 * 60 * 60 * 1000
  const s = await watching(t, { 42: 'open', 43: 'open' })
  const amp = plugin(t, s.cache, s.cwd)
  await call(amp, { number: 42 }, 'T-1')
  await call(amp, { number: 43 }, 'T-1')
  await call(amp, { number: 42 }, 'T-2')
  const { ctx } = handlerContext()
  await amp.webhooks.get('change-request-events:T-2')(delivery(answer), ctx)

  const start = Date.now()
  t.mock.timers.enable({ apis: ['Date'], now: start })
  s.world.states[42] = 'merged'
  await reload(t, s)
  t.mock.timers.setTime(start + 6 * day)
  let loaded = await reload(t, s)
  assert.deepEqual([...loaded.webhooks.keys()].sort(), ['change-request-events:T-1', 'change-request-events:T-2'])

  t.mock.timers.setTime(start + 8 * day)
  await reload(t, s)
  // T-2's entry, with its seen event ids, goes with its last change request.
  const state = await readFile(join(s.cache, 'change-request-webhooks.json'), 'utf8')
  assert.doesNotMatch(state, /T-2/)
  assert.match(state, /T-1/)
  const after = s.since()
  loaded = await reload(t, s)
  assert.deepEqual([...loaded.webhooks.keys()], ['change-request-events:T-1'])
  // Nothing of 42 is read any more; 43 still is.
  assert.equal(after().filter((r) => r.path.endsWith('/change-requests/42')).length, 0)
  assert.equal(after().filter((r) => r.path.endsWith('/change-requests/43')).length, 1)
})

test('a load that reads a merged change request open again clears its merged time', async (t) => {
  const day = 24 * 60 * 60 * 1000
  const s = await watching(t)
  const amp = plugin(t, s.cache, s.cwd)
  await call(amp, { number: 42 }, 'T-5')
  const kept = async () => /T-5/.test(await readFile(join(s.cache, 'change-request-webhooks.json'), 'utf8'))

  const start = Date.now()
  t.mock.timers.enable({ apis: ['Date'], now: start })
  s.world.states[42] = 'merged'
  await reload(t, s)
  t.mock.timers.setTime(start + 3 * day)
  s.world.states[42] = 'open'
  await reload(t, s)
  t.mock.timers.setTime(start + 5 * day)
  s.world.states[42] = 'merged'
  await reload(t, s)

  // Past 7 days from the first merge, but 5 from the second: kept.
  t.mock.timers.setTime(start + 10 * day)
  await reload(t, s)
  assert.ok(await kept())
  // More than 7 days after the second merge: dropped.
  t.mock.timers.setTime(start + 13 * day)
  await reload(t, s)
  assert.equal(await kept(), false)
})
