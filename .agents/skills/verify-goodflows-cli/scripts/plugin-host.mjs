// Loads the goodflows Amp plugin in a simulated Amp host, against the run's
// real GoodFlows server through the real CLI, does one action, and exits.
// Each call is one plugin load with the same cache directory, so a call is
// also a reload. Usage:
//
//   node plugin-host.mjs <state dir> <workspace> <plugin.ts> <action> [args] [options]
//
//   load                                 load, restore and recover, then exit
//   watch <thread> <change id> <version> call goodflows_watch_change from <thread>
//   watch-cr <thread> <number>           call goodflows_watch_change_request
//   deliver <thread>                     hand the thread's change webhook every change event
//                                        of the feed after the last one delivered, as Amp would
//   inject <thread> <body file>          hand the thread's change webhook a raw body
//
//   --fail-appends <n>   the first n appends to any thread fail
//   --fail-deletes <n>   the plugin's first n `goodflows cr webhooks delete` calls fail
//   --refuse-webhooks    Amp refuses to create webhooks, as for a thread outside an orb
//   --twice              deliver or inject each body twice at once
//   --during-recovery    deliver or inject as soon as the thread's change webhook is
//                        registered, while load recovery still runs, instead of after it:
//                        the bodies are read before the load, handed over at once, and the
//                        registration returns to recovery only once the hand-over started
//
// Appended messages go to <state dir>/messages.jsonl, the plugin's log to
// <state dir>/plugin.log, and the tool's result or error to stdout. Webhook
// URLs are stable per key, as Amp's are, and stored in <state dir>/urls.json;
// none of them is printed.
import { execFile } from 'node:child_process'
import { randomBytes } from 'node:crypto'
import { appendFile, chmod, mkdir, readFile, writeFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
import { promisify } from 'node:util'

const [stateDir, workspace, pluginPath, action, ...rest] = process.argv.slice(2)
if (!stateDir || !workspace || !pluginPath || !action) {
  console.error('usage: plugin-host.mjs <state dir> <workspace> <plugin.ts> load|watch|watch-cr|deliver|inject ...')
  process.exit(2)
}
const options = { failAppends: 0, failDeletes: 0, refuse: false, twice: false, duringRecovery: false }
const args = []
for (let i = 0; i < rest.length; i++) {
  if (rest[i] === '--fail-appends') options.failAppends = Number(rest[++i])
  else if (rest[i] === '--fail-deletes') options.failDeletes = Number(rest[++i])
  else if (rest[i] === '--refuse-webhooks') options.refuse = true
  else if (rest[i] === '--during-recovery') options.duringRecovery = true
  else if (rest[i] === '--twice') options.twice = true
  else args.push(rest[i])
}
await mkdir(stateDir, { recursive: true })
const logFile = join(stateDir, 'plugin.log')
const urlsFile = join(stateDir, 'urls.json')
const urls = JSON.parse(await readFile(urlsFile, 'utf8').catch(() => '{}'))
const logs = []
const log = async (line) => {
  logs.push(line)
  await appendFile(logFile, `${new Date().toISOString()} ${line}\n`)
}
const webhooks = new Map()
const tools = new Map()
let dispose
const run = promisify(execFile)

// The plugin runs `goodflows` from PATH, so a wrapper first on PATH fails its
// first n webhook deletions, counted in a file, and runs the real CLI otherwise.
if (options.failDeletes > 0) {
  const real = (await run('sh', ['-c', 'command -v goodflows'])).stdout.trim()
  const bin = join(resolve(stateDir), 'fail-deletes')
  await mkdir(bin, { recursive: true })
  const counter = join(bin, 'remaining')
  await writeFile(counter, String(options.failDeletes))
  const q = (text) => `'${text.replaceAll("'", "'\\''")}'`
  await writeFile(join(bin, 'goodflows'), [
    '#!/bin/sh',
    `if [ "$1 $2 $3" = "cr webhooks delete" ] && [ "$(cat ${q(counter)})" -gt 0 ]; then`,
    `  echo $(($(cat ${q(counter)}) - 1)) > ${q(counter)}`,
    '  echo "goodflows: injected failure of cr webhooks delete" >&2',
    '  exit 1',
    'fi',
    `exec ${q(real)} "$@"`,
    '',
  ].join('\n'))
  await chmod(join(bin, 'goodflows'), 0o755)
  process.env.PATH = `${bin}:${process.env.PATH}`
}

// The bodies to hand over are read before the plugin loads, so that with
// --during-recovery nothing stands between the registration and the hand-over.
const bodies = []
let cursor
if (action === 'deliver') {
  const [thread] = args
  const cursorFile = join(stateDir, `cursor-${thread}`)
  let after = (await readFile(cursorFile, 'utf8').catch(() => '')).trim()
  const { stdout } = await run('goodflows', ['config', 'show', '--json'], { cwd: workspace })
  const project = JSON.parse(stdout).reporting?.project
  for (;;) {
    const page = JSON.parse((await run('goodflows', ['events', '--json', '--wait', '0', '--limit', '200', ...(after ? ['--after', after] : [])], { cwd: workspace })).stdout.trim().split('\n').pop())
    for (const event of page.events) {
      if (['change_state_changed', 'change_pushed', 'change_deleted'].includes(event.type)) {
        bodies.push({ label: `event ${event.id} ${event.type} ${event.data?.change_id ?? ''}`, body: JSON.stringify({ format: 'goodflows-webhook/1', project, webhook_id: 'verify', event }) })
      }
      after = String(event.id)
    }
    if (Number.isInteger(page.next_cursor)) after = String(Math.max(Number(after || 0), page.next_cursor))
    if (page.events.length < 200) break
  }
  cursor = { file: cursorFile, after }
} else if (action === 'inject') {
  bodies.push({ label: `body ${args[1]}`, body: await readFile(args[1], 'utf8') })
}
// With --during-recovery, the load's registration of the target thread's
// change webhook waits until the hand-over has started, so recovery's own
// check of that thread's watches cannot finish first.
const target = (action === 'deliver' || action === 'inject') && options.duringRecovery ? `change-events:${args[0]}` : undefined
let started
const handOverStarted = new Promise((r) => { started = r })
if (target && bodies.length === 0) started()

const { default: install } = await import(pathToFileURL(resolve(pluginPath)).href)
install({
  threads: {
    get: (id) => ({
      id,
      appendUserMessage: async (message) => {
        if (options.failAppends > 0) {
          options.failAppends--
          throw new Error('Amp could not append the message (injected failure)')
        }
        await appendFile(join(stateDir, 'messages.jsonl'), `${JSON.stringify({ thread: id, at: new Date().toISOString(), content: message.content })}\n`)
      },
    }),
  },
  registerCommand() {},
  registerTool(definition) { tools.set(definition.name, definition) },
  async createWebhook({ key, handler }) {
    if (options.refuse) throw new Error('Amp webhooks are not available to this thread (injected refusal)')
    webhooks.set(key, handler)
    if (!urls[key]) {
      urls[key] = `https://hooks.verify.example/w/${encodeURIComponent(key)}/${randomBytes(16).toString('hex')}`
      await writeFile(urlsFile, JSON.stringify(urls))
    }
    if (key === target) {
      await log(`plugin host: holds the registration of ${key} until the hand-over starts`)
      await handOverStarted
      await log(`plugin host: returns the registration of ${key} to the plugin`)
    }
    return { url: urls[key] }
  },
  on() {},
  onDispose(callback) { dispose = callback },
  system: { cacheDirectory: join(stateDir, 'cache'), workspaceRoot: pathToFileURL(resolve(workspace)).href },
  helpers: { filePathFromURI: (uri) => decodeURIComponent(new URL(uri).pathname) },
  logger: { log: (...parts) => void log(parts.join(' ')) },
})

const until = async (condition, what) => {
  const deadline = Date.now() + 120_000
  while (!condition()) {
    if (Date.now() > deadline) throw new Error(`timed out waiting for ${what}`)
    await new Promise((r) => setTimeout(r, 50))
  }
}
const loaded = () => logs.some((l) => /GoodFlows finished backfilling/.test(l)) && logs.some((l) => /GoodFlows finished checking the change watches/.test(l))
const context = (thread) => ({ thread: { id: thread }, signal: new AbortController().signal })
const hidden = (text) => Object.values(urls).reduce((t, url) => t.replaceAll(url, '<webhook URL>'), String(text))
// Waits until the thread's change webhook can take a delivery: after the load
// by default, or with --during-recovery as soon as it is registered.
const ready = (thread) => options.duringRecovery
  ? until(() => webhooks.has(`change-events:${thread}`), `the change webhook of ${thread}`)
  : until(loaded, 'the load to finish')
const handlerContext = { thread: { id: 'T-amp-reported' }, logger: { log: (...parts) => void log(parts.join(' ')) }, signal: new AbortController().signal }

let handedOver = 0
const handOver = async (thread, body) => {
  const handler = webhooks.get(`change-events:${thread}`)
  if (!handler) throw new Error(`no change webhook is registered for ${thread}; watch a change from it first`)
  // Bodies handed over at once share a millisecond; --twice repeats one id on purpose.
  const delivery = { id: `verify-${++handedOver}-${Date.now()}`, headers: {}, receivedAt: new Date().toISOString(), body: new TextEncoder().encode(body) }
  const during = !loaded()
  const pending = Promise.allSettled((options.twice ? [1, 2] : [1]).map(() => handler(delivery, handlerContext)))
  await log(`plugin host: handed delivery ${delivery.id} to the handler ${during ? 'while load recovery still runs' : 'after the load finished'}`)
  if (during) console.log('delivery handed over while load recovery still runs')
  started()
  const results = await pending
  for (const r of results) console.log(r.status === 'fulfilled' ? 'delivery accepted' : `delivery failed, so GoodFlows would deliver it again: ${hidden(r.reason?.message ?? r.reason)}`)
}

let code = 0
try {
  if (action === 'load') {
    await until(loaded, 'the load to finish')
  } else if (action === 'watch' || action === 'watch-cr') {
    const [thread, ...input] = args
    const tool = tools.get(action === 'watch' ? 'goodflows_watch_change' : 'goodflows_watch_change_request')
    const params = action === 'watch' ? { change_id: input[0], version: Number(input[1]) } : { number: Number(input[0]) }
    try {
      console.log(hidden(await tool.execute(params, context(thread))))
    } catch (error) {
      console.log(`tool failed: ${hidden(error.message ?? error)}`)
      code = 1
    }
    await until(loaded, 'the load to finish')
  } else if (action === 'deliver' || action === 'inject') {
    const [thread] = args
    await ready(thread)
    if (options.duringRecovery) {
      // All at once: each hand-over starts its handler before the next awaits.
      await Promise.all(bodies.map(({ label, body }) => { console.log(label); return handOver(thread, body) }))
    } else {
      for (const { label, body } of bodies) {
        console.log(label)
        await handOver(thread, body)
      }
    }
    if (cursor) await writeFile(cursor.file, cursor.after)
    await until(loaded, 'the load to finish')
  } else {
    throw new Error(`unknown action ${action}`)
  }
} catch (error) {
  console.log(`plugin host failed: ${hidden(error.message ?? error)}`)
  code = 1
}
dispose?.()
process.exit(code)
