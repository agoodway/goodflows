import assert from 'node:assert/strict'
import { execFile } from 'node:child_process'
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { test } from 'node:test'
import { promisify } from 'node:util'
import install from '../.amp/plugins/goodflows.ts'

const exec = promisify(execFile)
const binary = resolve('target/debug/goodflows')

// Installs the plugin into a simulated Amp host that records commands, tools
// and webhooks. Webhook URLs are stable per key, as Amp's are.
function plugin(t, cacheDirectory, workspace) {
  const commands = new Map()
  const tools = new Map()
  const webhooks = new Map()
  const logs = []
  let dispose
  install({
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
  return { commands, tools, webhooks, logs }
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

const stored = (body) => [201, { data: { id: 'wh-1', change_request: body.change_request, types: body.types, url_host: 'hooks.ampcode.example', state: 'active' } }]

// Change request 42 in `state`; webhook registrations answered by `add`.
const routes = (crState = () => 'open', add = (r) => stored(r.body)) => (r) => {
  if (r.method === 'GET' && r.path === '/api/v1/projects/goodcases/change-requests/42') {
    return [200, { data: { number: 42, title: 'Add login', state: crState(), source_branch: 'feat/login', target_branch: 'main' } }]
  }
  if (r.method === 'POST' && r.path === '/api/v1/projects/goodcases/webhooks') return add(r)
}

const posts = (server) => server.requests.filter((r) => r.method === 'POST')

async function until(condition) {
  for (let n = 0; n < 300 && !condition(); n++) await new Promise((r) => setTimeout(r, 10))
  assert.ok(condition())
}

function thread(id) {
  const messages = []
  return { messages, thread: { id, appendUserMessage: async (message, options) => { messages.push({ message, options }) } } }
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

test('the watch tool registers a per-thread webhook through the real CLI without exposing the URL', async (t) => {
  const server = await goodflowsServer(t, routes())
  const amp = plugin(t, join(server.cwd, 'cache'), server.cwd)
  const { thread: owner } = thread('T-1')
  const result = await amp.tools.get('goodflows_watch_change_request').execute({ number: 42 }, { thread: owner, signal: new AbortController().signal })
  assert.deepEqual([...amp.webhooks.keys()], ['change-request-events:T-1'])
  const post = server.requests.at(-1)
  assert.equal(post.method, 'POST')
  assert.equal(post.path, '/api/v1/projects/goodcases/webhooks')
  assert.deepEqual(post.body, {
    url: 'https://hooks.ampcode.example/w/change-request-events%3AT-1/secret-token',
    change_request: 42, types: ['answer_recorded', 'task_created', 'verdict_changed'],
  })
  assert.match(result, /wh-1/)
  assert.match(result, /#42/)
  assert.doesNotMatch(result, /secret-token/)

  // A reloaded plugin registers the watched thread's webhook again with Amp and,
  // since its change request is open, with GoodFlows, which reactivates a
  // webhook disabled when its key was revoked.
  const reloaded = plugin(t, join(server.cwd, 'cache'), server.cwd)
  await until(() => posts(server).length === 2)
  assert.deepEqual([...reloaded.webhooks.keys()], ['change-request-events:T-1'])
  assert.deepEqual(posts(server)[1].body, post.body)
})

test('on load a merged change request keeps its handler but is not registered with GoodFlows again', async (t) => {
  let crState = 'open'
  const server = await goodflowsServer(t, routes(() => crState))
  const amp = plugin(t, join(server.cwd, 'cache'), server.cwd)
  await amp.tools.get('goodflows_watch_change_request').execute({ number: 42 }, { thread: thread('T-4').thread, signal: new AbortController().signal })
  crState = 'merged'
  const reloaded = plugin(t, join(server.cwd, 'cache'), server.cwd)
  await until(() => server.requests.filter((r) => r.method === 'GET').length === 1 && reloaded.webhooks.size === 1)
  await new Promise((r) => setTimeout(r, 200))
  assert.equal(posts(server).length, 1)
  assert.deepEqual([...reloaded.webhooks.keys()], ['change-request-events:T-4'])
})

test('a registration the server refuses on load ends the watch', async (t) => {
  let refuse = false
  const server = await goodflowsServer(t, routes(undefined, (r) => refuse ? [422, { errors: { url: [`${r.body.url} is refused`] } }] : stored(r.body)))
  const amp = plugin(t, join(server.cwd, 'cache'), server.cwd)
  await amp.tools.get('goodflows_watch_change_request').execute({ number: 42 }, { thread: thread('T-5').thread, signal: new AbortController().signal })
  refuse = true
  const reloaded = plugin(t, join(server.cwd, 'cache'), server.cwd)
  await until(() => posts(server).length === 2 && reloaded.logs.some((l) => /422/.test(l)))
  assert.ok(reloaded.logs.every((l) => !/secret-token/.test(l)), reloaded.logs.join('\n'))
  // The next load still registers the Amp handler, but asks GoodFlows nothing.
  const again = plugin(t, join(server.cwd, 'cache'), server.cwd)
  await until(() => again.webhooks.size === 1)
  await new Promise((r) => setTimeout(r, 200))
  assert.equal(server.requests.length, 3)
})

test('a refused registration fails the tool without the URL and records nothing', async (t) => {
  // A server that echoes the URL must still not get it into the thread.
  const server = await goodflowsServer(t, routes(undefined, (r) => [422, { errors: { url: [`${r.body.url} is not allowed`] } }]))
  const amp = plugin(t, join(server.cwd, 'cache'), server.cwd)
  const { thread: owner } = thread('T-2')
  await assert.rejects(
    amp.tools.get('goodflows_watch_change_request').execute({ number: 42, types: ['answer_recorded'] }, { thread: owner, signal: new AbortController().signal }),
    (error) => /422/.test(error.message) && !/secret-token/.test(error.message),
  )
  const reloaded = plugin(t, join(server.cwd, 'cache'), server.cwd)
  await new Promise((r) => setTimeout(r, 100))
  assert.equal(reloaded.webhooks.size, 0)
})

test('a delivery wakes the owning thread once per GoodFlows event', async (t) => {
  const server = await goodflowsServer(t, routes())
  const amp = plugin(t, join(server.cwd, 'cache'), server.cwd)
  const owner = thread('T-3')
  await amp.tools.get('goodflows_watch_change_request').execute({ number: 42 }, { thread: owner.thread, signal: new AbortController().signal })
  const handler = amp.webhooks.get('change-request-events:T-3')
  const ctx = { thread: owner.thread, logger: { log() {} }, signal: new AbortController().signal }

  await handler(delivery(answer), ctx)
  assert.equal(owner.messages.length, 1)
  const { message, options } = owner.messages[0]
  assert.equal(message.type, 'user-message')
  assert.deepEqual(options, { steer: true })
  assert.match(message.content, /answer_recorded on change request #42/)
  assert.match(message.content, /u-tim/)
  assert.match(message.content, /request_change/)
  assert.match(message.content, /Add a down migration/)
  assert.match(message.content, /goodflows cr review -n 42/)
  assert.match(message.content, /untrusted/)

  // GoodFlows redelivers the event, which Amp sees as a new webhook event.
  await handler(delivery(answer, 'amp-2'), ctx)
  // Concurrent duplicates of a new event append once.
  const verdict = { ...answer, id: 1044, type: 'verdict_changed', actor: null, data: { from: 'needs_review', to: 'blocked' } }
  await Promise.allSettled([handler(delivery(verdict, 'amp-3'), ctx), handler(delivery(verdict, 'amp-4'), ctx)])
  await handler(delivery(verdict, 'amp-5'), ctx)
  assert.equal(owner.messages.length, 2)
  assert.match(owner.messages[1].message.content, /needs_review -> blocked/)

  // Anything but a goodflows-webhook/1 payload with an event id is ignored.
  await handler({ ...delivery(answer), body: new TextEncoder().encode('{"format":"other"}') }, ctx)
  await handler({ ...delivery(answer), body: new TextEncoder().encode('not json') }, ctx)
  assert.equal(owner.messages.length, 2)
})
