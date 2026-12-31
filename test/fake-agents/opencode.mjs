// A stand-in for OpenCode 2 (`opencode`), shaped as 2.7.0 was measured: what a
// test can observe of it, deterministically and with no network, so the host's
// tests never run the real one.
//
// - It refuses to start without FLOTI_OPENCODE_DIR, the folder a test gives it
//   in place of the user's, and with a variable of its own that names a folder
//   outside it. Its run log is `<folder>/fake-agent/<pid>.json`, in the shared
//   shape (`common.mjs`).
// - `--version` prints `2.7.0` (a `fake-version` file in the folder, else
//   `FAKE_AGENT_VERSION`, changes it). Each question put to it is a line of
//   `fake-asks.log`. Reporting a version 1, it does nothing else.
// - `service start`, and a start without `--standalone`, look for turns that
//   have not ended, as its background service does when it starts. A session
//   that is marked (`metadata.codemodeAgent`) is closed. The turn of any other
//   is taken up there, with none of the launch's rules: a line of
//   `taken-up.log`.
//
// It loads the plugins its config names as OpenCode does, the TypeScript as it
// is, and gives them its API, so Floti's own plugin runs here. The points that
// plugin is built around are the real program's:
//
// - The screen puts a model of its own on the session with each message it
//   sends: until it has sent one, the last used in `model.json`, or a free one
//   of the cloud's; the config's `model` does not hold. In a session with
//   messages it goes by the session's model, with the effort `model.json` has
//   for it. After its first it goes by the session's.
// - A message waits for the plugins to be set up, so one awaited while a
//   plugin is being set up never goes out.
// - `--prompt` is sent in a new session, and stays in the box of one that is
//   there already.
// - A closed session refuses every message.
// - A plugin may give a request another model of the same provider. With one of
//   another provider the turn fails, and nothing is sent.
// - It asks nothing before a command line with no command in it, such as a lone
//   redirect, nor before a tool of another plugin.
// - Two Escapes in one write are no key, and a Stop takes two presses. It stops
//   the session on screen and none of its children.
//
// What is typed at its prompt, once Enter submits it:
//
//   /exit, /crash [code]
//   /busy <ms>|hold  a turn that lasts, until `/idle [text]` ends it
//   /wait [two]    asks before a command, or before two
//   /act <kind> <target>  one of its own tools: read, write, edit, run, fetch,
//                  or `other`, a tool of another plugin
//   /fail <why>    a turn that fails
//   /mcp <server> <tool> [json]  a tool of a server in its config
//   /child <line>  a subagent, which takes the line as its task
//   /new           another session with the next message
//   /shell <line>, /report <state> [text], /flood [n]
//   anything else  a prompt: a turn, recorded and answered

import childProcess from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { EventEmitter } from 'node:events'
import { appendFileSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { syncBuiltinESMExports } from 'node:module'
import { basename, dirname, isAbsolute, join, relative, resolve } from 'node:path'
import { PassThrough } from 'node:stream'
import { pathToFileURL } from 'node:url'
import {
  ENABLE_BRACKETED_PASTE,
  fakeVersion,
  holdReading,
  holdWhile,
  InputReader,
  parseArgv,
  RunLog,
  runShell,
  UsageError,
  watchOwner,
  writeJsonAtomically
} from './common.mjs'

const BACKEND = 'opencode'
const FOLDER_ENV = 'FLOTI_OPENCODE_DIR'
const DEFAULT_VERSION = '2.7.0'
const CLOUD_MODEL = { providerID: 'opencode', id: 'free-demo' }
/** How long the first press of a stop key waits for the second. */
const SECOND_PRESS_WITHIN_MS = 5000

const argv = process.argv.slice(2)
const out = (text) => process.stdout.write(text)
const fail = (message, code = 1) => {
  process.stderr.write(`${message}\n`)
  process.exit(code)
}

const OPTION_SPEC = {
  commands: ['service'],
  options: {
    '--version': { key: 'version', arity: 'flag' },
    '-v': { key: 'version', arity: 'flag' },
    '--standalone': { key: 'standalone', arity: 'flag' },
    '--session': { key: 'session', arity: 'value' },
    '-s': { key: 'session', arity: 'value' },
    '--prompt': { key: 'prompt', arity: 'value' },
    '-p': { key: 'prompt', arity: 'value' }
  }
}

let parsed
try {
  parsed = parseArgv(argv, OPTION_SPEC)
} catch (error) {
  if (!(error instanceof UsageError)) throw error
  fail(`Error: ${error.message}`)
}
const opts = parsed.options

const folder = (process.env[FOLDER_ENV] ?? '').trim()
const own = (name) => join(folder, name)
const holds = (name) => folder !== '' && existsSync(own(name))
const VERSION = (holds('fake-version') ? readFileSync(own('fake-version'), 'utf8').trim() : '') || fakeVersion(DEFAULT_VERSION)

if (folder !== '') {
  mkdirSync(folder, { recursive: true })
  appendFileSync(own('fake-asks.log'), `${argv.join(' ')}\n`)
}
if (opts.version) {
  out(`${VERSION}\n`)
  process.exit(0)
}
if (folder === '') fail(`Error: the fake opencode runs only with ${FOLDER_ENV} set, so it never reads the user's own`)
for (const name of ['XDG_CONFIG_HOME', 'XDG_DATA_HOME', 'XDG_STATE_HOME', 'XDG_CACHE_HOME', 'OPENCODE_DB']) {
  const inside = relative(folder, process.env[name] ?? '')
  if (process.env[name] === undefined || inside.startsWith('..') || isAbsolute(inside)) {
    fail(`Error: the fake opencode was given a ${name} outside ${FOLDER_ENV}`)
  }
}
if (VERSION.startsWith('1.')) fail('Error: the fake opencode has no version 1 but its number')

const readJson = (file) => {
  try {
    return JSON.parse(readFileSync(file, 'utf8'))
  } catch {
    return undefined
  }
}

// ---------------------------------------------------------------------------
// Its sessions, a file each in place of its database
// ---------------------------------------------------------------------------

const sessionsDir = join(process.env.XDG_DATA_HOME, 'opencode', 'sessions')
const sessionFile = (id) => join(sessionsDir, `${id}.json`)

const stored = (id) => readJson(sessionFile(id))
const store = (session) => writeJsonAtomically(sessionFile(session.id), session)

function sessionOf(id) {
  const session = stored(id)
  if (session === undefined) throw new Error(`Session not found: ${id}`)
  return session
}

/** Changes what is stored of a session, which another OpenCode may have changed since. */
function change(id, apply) {
  const session = sessionOf(id)
  apply(session)
  store(session)
  return session
}

const allSessions = () => {
  try {
    return readdirSync(sessionsDir)
      .filter((name) => name.endsWith('.json'))
      .flatMap((name) => readJson(join(sessionsDir, name)) ?? [])
  } catch {
    return []
  }
}

/** What the background service does with the turns it finds as it starts. */
function sweep() {
  for (const { id, claimed, metadata } of allSessions()) {
    if (!claimed) continue
    change(id, (session) => {
      session.claimed = false
      if (metadata?.codemodeAgent !== undefined) session.metadata.codemodeAgent.closed = true
      else appendFileSync(own('taken-up.log'), `${id}\n`)
    })
  }
}

if (parsed.command === 'service') {
  if (parsed.rest[0] === 'start') sweep()
  process.exit(0)
}
if (!opts.standalone) sweep()

// ---------------------------------------------------------------------------
// Its config and its run log
// ---------------------------------------------------------------------------

const cwd = process.cwd()

/** `value` with each `{env:NAME}` in it filled in. */
function filled(value) {
  if (typeof value === 'string') return value.replace(/\{env:(\w+)\}/g, (_, name) => process.env[name] ?? '')
  if (Array.isArray(value)) return value.map(filled)
  if (typeof value !== 'object' || value === null) return value
  return Object.fromEntries(Object.entries(value).map(([key, inner]) => [key, filled(inner)]))
}

const given = (name) => (process.env[name] === undefined ? {} : JSON.parse(process.env[name]))
/** The user's config and the project's, then the one given inline. */
const configs = [
  readJson(join(process.env.XDG_CONFIG_HOME, 'opencode', 'opencode.json')) ?? {},
  readJson(join(cwd, 'opencode.json')) ?? {},
  given('OPENCODE_CONFIG_CONTENT')
].map(filled)
const config = {
  automations: configs.map((one) => one.automations).findLast((value) => value !== undefined) ?? true,
  permissions: configs.flatMap((one) => one.permissions ?? []),
  plugins: configs.flatMap((one) => one.plugins ?? []),
  servers: Object.assign({}, ...configs.map((one) => one.mcp?.servers ?? {})),
  instructions: configs.flatMap((one) => one.instructions ?? []),
  skills: configs.flatMap((one) => one.skills ?? [])
}
const screenConfig = given('OPENCODE_CLI_CONFIG_CONTENT')
const stopKeys = (screenConfig.keybinds?.['session.interrupt'] ?? 'escape').split(',')

const isReopened = opts.session !== undefined && stored(opts.session) !== undefined
const runLog = new RunLog(folder, {
  backend: BACKEND,
  argv,
  conversation: opts.session ?? null,
  resumed: isReopened,
  openingPrompt: opts.prompt ?? null,
  model: null,
  effort: null,
  automations: config.automations,
  tabs: screenConfig.tabs?.mode ?? 'on',
  // Every message a turn took, with the model it went to and who sent it.
  turns: [],
  // Every message that was refused, and why.
  refused: [],
  launchDir: (process.env.FLOTI_LAUNCH_DIR ?? '').trim() || null,
  given: Object.fromEntries(Object.entries(process.env).filter(([name]) => /^(OPENCODE|AI_AGENT$)/.test(name))),
  hooks: [],
  screen: null,
  actions: [],
  mcpCalls: [],
  mcpTools: {},
  instructions: '',
  notices: []
})
const log = runLog.data
const saveLog = () => runLog.save()
saveLog()

// ---------------------------------------------------------------------------
// The screen and its reports
// ---------------------------------------------------------------------------

let box = ''
/** What is on screen: the home page, or a session. */
let route = isReopened ? { type: 'session', sessionID: opts.session } : { type: 'home' }

const drawPrompt = () => out(`\r\x1b[2K> ${box.replaceAll('\n', '\r\n  ')}`)

function show(text) {
  out(`\r\n${text.replaceAll('\n', '\r\n')}\r\n\r\n`)
  drawPrompt()
}

function notice(text) {
  log.notices.push(text)
  saveLog()
  show(text)
}

const b64 = (text) => Buffer.from(text, 'utf8').toString('base64')

/** Writes its OSC 7501 report of `state` twice, for the terminal and for the session on screen. */
function report(state, more = [], message = null) {
  const id = route.type === 'session' ? [[`id=${route.sessionID}`]] : []
  for (const names of [[], ...id]) {
    const said = [`state=${state}`, ...more, ...names, 'app=opencode', ...(message === null ? [] : [`msg=${b64(message)}`])]
    out(`\x1b]7501;${said.join(':')}\x07`)
  }
}

let exiting = false
function exit(code) {
  if (exiting) return
  exiting = true
  log.exitCode = code
  saveLog()
  process.exit(code)
}

// ---------------------------------------------------------------------------
// The hook, as a plugin starts it
// ---------------------------------------------------------------------------

/** What is kept of each tool call, by its id, which its hook's answer is noted on. */
const entries = new Map()

const hookDelayMs = () => (holds('hook-delay-ms') ? Number(readFileSync(own('hook-delay-ms'), 'utf8').trim()) || 0 : 0)

/** What the hook printed as an answer: `allow`, `ask`, `deny` or `none`. */
function answerIn(printed) {
  try {
    const said = JSON.parse(printed).answer
    return ['allow', 'ask', 'deny'].includes(said) ? said : 'none'
  } catch {
    return 'none'
  }
}

/** The child of one run of the hook, seen from between it and the plugin. */
class HookChild extends EventEmitter {
  constructor(child) {
    super()
    this.stdin = new PassThrough()
    this.stdout = new PassThrough()
    this.kill = () => child.kill()
    let input = ''
    let printed = ''
    this.stdin.on('data', (chunk) => {
      input += chunk
    })
    this.stdin.pipe(child.stdin)
    // Its own input is closed when it ends without reading it.
    child.stdin.on('error', () => {})
    child.stdout.on('data', (chunk) => {
      printed += chunk
    })
    child.stdout.pipe(this.stdout)
    let error = null
    child.on('error', (problem) => {
      error = String(problem.message)
      this.ended(input, printed, null, error)
      this.emit('error', problem)
    })
    child.on('close', (code) => {
      if (error !== null) return
      setTimeout(() => {
        this.ended(input, printed, code, null)
        this.emit('close', code)
      }, hookDelayMs())
    })
  }

  ended(input, printed, code, error) {
    let event = null
    let callId
    try {
      ;({ event, callId } = JSON.parse(input))
    } catch {
      // It never got its input.
    }
    const said = answerIn(printed)
    log.hooks.push({ event, answer: said, runs: [{ code, stderr: '', error }] })
    if (event === 'evaluate' && entries.has(callId)) entries.get(callId).answer = said
    saveLog()
  }
}

const realSpawn = childProcess.spawn
childProcess.spawn = (program, args, options) => {
  const child = realSpawn(program, args, options)
  return Array.isArray(args) && args[0] === 'hook' ? new HookChild(child) : child
}
syncBuiltinESMExports()

// ---------------------------------------------------------------------------
// Its plugins
// ---------------------------------------------------------------------------

const hooks = { evaluate: [], prompt: [], 'experimental.model.resolve': [], 'execute.before': [], 'execute.after': [] }
const listeners = new Set()
let pluginsAreReady
const pluginsReady = new Promise((ready) => {
  pluginsAreReady = ready
})

/** Tells every plugin that listens of `type`. */
function emit(type, data) {
  for (const heard of listeners) heard({ id: `evt_${randomUUID()}`, created: Date.now(), type, data })
}

const infoOf = ({ id, parentID, title, model, metadata, directory }) => ({
  id,
  ...(parentID === undefined ? {} : { parentID }),
  title,
  model,
  metadata,
  location: { directory }
})

/** Has each hook on `name` change `event`, in the order the plugins were loaded. */
async function askHooks(name, event) {
  for (const run of hooks[name]) await run(event)
  return event
}

const hookOn = (names) => async (name, run) => {
  if (!names.includes(name)) throw new Error(`no hook ${name}`)
  hooks[name].push(run)
  return { dispose: () => hooks[name].splice(hooks[name].indexOf(run), 1) }
}

function createSession({ id = `ses_${randomUUID().replaceAll('-', '')}`, model, metadata, parentID }) {
  const there = stored(id)
  if (there !== undefined) return there
  const session = { id, parentID, title: 'New session', model, metadata, directory: cwd, claimed: false, messages: [] }
  store(session)
  emit('session.created', { sessionID: id, parentID, title: session.title, model, metadata })
  noteModel(session)
  return session
}

/** Keeps in the log what the session on screen would run with. */
function noteModel({ id, model }) {
  if (id !== log.conversation) return
  log.model = model === undefined ? null : `${model.providerID}/${model.id}`
  log.effort = model?.variant ?? null
  saveLog()
}

function switchModel(id, model) {
  const { model: previous } = sessionOf(id)
  noteModel(change(id, (session) => (session.model = model)))
  emit('session.model.selected', { sessionID: id, model, previous })
}

const context = (options) => ({
  options,
  location: { directory: cwd },
  permission: {
    hook: hookOn(['evaluate']),
    async assert({ sessionID, action, resources, metadata, source }) {
      const turn = turns.get(sessionID)
      await permit(turn, { id: source.id, entry: entries.get(source.id) }, action, resources, metadata)
    },
    async reply({ requestID, decision, message }) {
      const asked = dialogs.find((one) => one.id === requestID)
      if (asked === undefined) throw new Error(`Permission request not found: ${requestID}`)
      asked.settle(decision, message)
    }
  },
  tool: { hook: hookOn(['execute.before', 'execute.after']) },
  mcp: { list: async () => ({ data: Object.keys(config.servers).map((name) => ({ name, status: { status: 'connected' } })) }) },
  command: { list: async () => ({ data: [{ name: 'review', description: 'Review the changes' }] }) },
  model: {
    list: async () => ({
      data: allSessions().flatMap(({ model }) => (model === undefined ? [] : [{ ...model, limit: { context: 200_000, output: 32_000 } }]))
    })
  },
  event: {
    async *subscribe({ signal } = {}) {
      const waiting = []
      let wake = () => {}
      const heard = (event) => {
        waiting.push(event)
        wake()
      }
      listeners.add(heard)
      signal?.addEventListener('abort', () => wake())
      try {
        while (!signal?.aborted) {
          if (waiting.length > 0) yield waiting.shift()
          else await new Promise((woken) => (wake = woken))
        }
      } finally {
        listeners.delete(heard)
      }
    }
  },
  session: {
    hook: hookOn(['prompt', 'experimental.model.resolve']),
    create: async (input) => infoOf(createSession(input)),
    get: async ({ sessionID }) => infoOf(sessionOf(sessionID)),
    list: async ({ parentID } = {}) => ({
      data: allSessions()
        .filter((session) => parentID === undefined || session.parentID === parentID)
        .map(infoOf)
    }),
    async update({ sessionID, metadata, title }) {
      change(sessionID, (session) => {
        if (metadata !== undefined) session.metadata = metadata
        if (title !== undefined) session.title = title
      })
    },
    switchModel: async ({ sessionID, model }) => switchModel(sessionID, model),
    async prompt({ sessionID, text, metadata }) {
      await pluginsReady
      const id = `msg_${randomUUID()}`
      await take(sessionID, text, { by: 'plugin', metadata })
      return { id, sessionID, type: 'user', payload: { text, metadata } }
    },
    interrupt: async ({ sessionID }) => ({ interrupted: interrupt(sessionID) })
  }
})

/** Loads each plugin its config names. One that cannot be is told of, and the rest go on. */
async function loadPlugins() {
  for (const { package: path, options } of config.plugins) {
    const file = join(path, 'index.ts')
    try {
      if (!existsSync(file)) throw new Error(`no plugin at ${path}`)
      const { default: plugin } = await import(pathToFileURL(file).href)
      await plugin.setup(context(options ?? {}))
      const screen = join(path, 'tui.ts')
      if (existsSync(screen)) (await import(pathToFileURL(screen).href)).default.setup({ ui: { router: { current: () => route } } })
    } catch (error) {
      notice(`Plugin failed: ${String(error?.message ?? error)}`)
    }
  }
  pluginsAreReady()
}

// ---------------------------------------------------------------------------
// Permissions
// ---------------------------------------------------------------------------

/** The dialogs that are open, the one on screen first. */
const dialogs = []

function drawDialog() {
  const [asked] = dialogs
  if (asked === undefined) return
  const words = asked.reasoning ? 'Tell OpenCode what to do differently' : ' > Allow once\n   Always allow\n   Reject'
  out(`\r\nPermission required: ${asked.action} ${asked.resources.join(', ')}\r\n${words.replaceAll('\n', '\r\n')}`)
}

/** Asks a person, and answers what they decided. A Stop of the turn closes it. */
function askPerson({ sessionID, action, resources, source, message, signal }) {
  const id = `per_${randomUUID()}`
  emit('permission.asked', { id, sessionID, action, resources, source, message })
  return new Promise((decided) => {
    const asked = { id, sessionID, action, resources, reasoning: false }
    asked.settle = (decision) => {
      const at = dialogs.indexOf(asked)
      if (at < 0) return
      dialogs.splice(at, 1)
      emit('permission.replied', { sessionID, requestID: id, reply: decision })
      if (dialogs.length === 0) report(isWorking() ? 'working' : 'idle')
      else drawDialog()
      decided(decision)
    }
    signal.addEventListener('abort', () => asked.settle('reject'))
    dialogs.push(asked)
    if (dialogs.length === 1) drawDialog()
    report('blocked', ['kind=permission'], `${action} ${resources.join(', ')}`)
  })
}

const matches = (pattern, text) =>
  new RegExp(`^${pattern.replace(/[.+^${}()|[\]\\]/g, '\\$&').replaceAll('*', '.*')}$`, 's').test(text)

/** A call that was refused, by a rule or by a person. */
class Refused extends Error {}
/** A person's no to a call of the session on screen, which ends its turn. */
class Declined extends Refused {}
/** The turn was stopped. */
class Stopped extends Error {}
/** The turn failed, as one whose provider answers with an error does. */
class Failed extends Error {}

/** Whether `call` may do `action` to `resources`: the config's rules, then the plugins', then a person. */
async function permit(turn, call, action, resources, metadata) {
  const effectOf = (resource) =>
    config.permissions.findLast((rule) => matches(rule.action, action) && matches(rule.resource, resource))?.effect ?? 'allow'
  const effects = resources.map(effectOf)
  if (effects.includes('deny')) throw new Refused(`Permission denied: ${action}`)
  const source = { type: 'tool', messageID: 'msg_fake', id: call.id }
  const event = {
    sessionID: turn.sessionID,
    agent: 'build',
    action,
    resources,
    metadata,
    source,
    effect: effects.includes('ask') ? 'ask' : 'allow'
  }
  try {
    await askHooks('evaluate', event)
  } catch {
    throw new Refused('a plugin threw')
  }
  if (turn.signal.aborted) throw new Stopped()
  if (event.effect === 'allow') return
  if (event.effect === 'deny') throw new Refused(event.message ?? `Permission denied: ${action}`)
  call.entry.asked = true
  saveLog()
  const decision = await askPerson({ ...event, signal: turn.signal })
  if (turn.signal.aborted) throw new Stopped()
  if (decision === 'reject') throw new (turn.sessionID === route.sessionID ? Declined : Refused)('The user rejected this.')
}

// ---------------------------------------------------------------------------
// Turns
// ---------------------------------------------------------------------------

/** The turn that runs in each session that has one, by the session's id. */
const turns = new Map()

/** Whether the session on screen works, or something it started does. */
function isWorking() {
  return turns.size > 0
}

/**
 * Takes a message for a session: the plugins see it first, and one that throws
 * keeps it out. In a turn it joins it.
 */
async function take(sessionID, text, { by, metadata = {} }) {
  const refuse = (error) => {
    log.refused.push({ text, by, why: String(error?.message ?? error) })
    saveLog()
    throw error
  }
  if (sessionOf(sessionID).metadata?.codemodeAgent?.closed === true) {
    refuse(new Error(`Session is closed and read-only: ${sessionID}`))
  }
  try {
    await askHooks('prompt', { sessionID, text, metadata })
  } catch (error) {
    refuse(error)
  }
  emit('session.inbox.enqueued', { sessionID, item: { type: 'user', payload: { text } }, delivery: 'steer' })
  const running = turns.get(sessionID)
  if (running !== undefined) {
    running.steering.push({ text, by })
    return
  }
  void runTurn(sessionID, { text, by })
}

/** One turn: the message it began with, and each that joined it. */
async function runTurn(sessionID, first) {
  const stop = new AbortController()
  const turn = { sessionID, steering: [], stop, signal: stop.signal, release: null, usingTool: false }
  turns.set(sessionID, turn)
  change(sessionID, (session) => (session.claimed = true))
  emit('session.execution.started', { sessionID })
  report('working')
  let ending = 'succeeded'
  let failure
  for (let next = first; next !== undefined; next = turn.steering.shift()) {
    const { model: chosen } = change(sessionID, (session) => session.messages.push({ role: 'user', text: next.text }))
    const request = { sessionID, agent: 'build', kind: 'primary', model: chosen ?? CLOUD_MODEL }
    const { model } = await askHooks('experimental.model.resolve', { ...request })
    if (model.providerID !== request.model.providerID) {
      notice(`Model unavailable: ${model.providerID}/${model.id}`)
      ending = 'failed'
      break
    }
    const isMain = sessionID === log.conversation
    log.turns.push({
      sessionID,
      text: next.text,
      by: next.by,
      model: `${model.providerID}/${model.id}`,
      effort: model.variant ?? null
    })
    if (isMain && next !== first) log.joined.push(next.text)
    saveLog()
    try {
      const said = await perform(turn, next.text)
      change(sessionID, (session) => session.messages.push({ role: 'assistant', text: said }))
      if (sessionID === route.sessionID) show(said)
      const tokens = { input: 1000, output: 20, reasoning: 0, cache: { read: 200, write: 0 } }
      emit('session.step.ended', { sessionID, tokens, cost: 0, finish: 'stop' })
    } catch (error) {
      if (error instanceof Failed) failure = { message: error.message }
      else if (!(error instanceof Stopped || error instanceof Declined)) throw error
      ending = failure === undefined ? 'interrupted' : 'failed'
      break
    }
  }
  turns.delete(sessionID)
  change(sessionID, (session) => (session.claimed = false))
  emit(`session.execution.${ending}`, { sessionID, ...(failure === undefined ? {} : { error: failure }) })
  if (!isWorking()) report('idle')
  if (sessionID === route.sessionID) {
    if (ending === 'interrupted') show('Interrupted')
    if (failure !== undefined) show(failure.message)
    holdReading(own('hold-reading'))
  }
  const { parentID } = sessionOf(sessionID)
  if (parentID !== undefined) {
    await take(parentID, `<background-result kind="subagent" sessionID="${sessionID}">${ending}</background-result>`, { by: 'task' })
  }
}

/** Stops the turn of a session, and answers whether it had one. */
function interrupt(sessionID) {
  const turn = turns.get(sessionID)
  if (turn === undefined || turn.signal.aborted) return false
  if (sessionID === log.conversation) {
    log.interrupts += 1
    saveLog()
  }
  turn.stop.abort()
  turn.release?.(null)
  return true
}

/** What one message has it do: answers what it said. */
async function perform(turn, line) {
  const trimmed = line.trim()
  const [command, arg] = trimmed.split(/\s+/, 2)
  const rest = trimmed.slice(command.length).trim()
  switch (command) {
    case '/busy': {
      const timer = arg === 'hold' ? undefined : setTimeout(() => turn.release('Done.'), Number(arg) || 1000)
      const said = await new Promise((release) => (turn.release = release))
      clearTimeout(timer)
      turn.release = null
      if (turn.signal.aborted) throw new Stopped()
      return said
    }
    case '/wait': {
      const ask = (target) => useTool(turn, { entry: {}, tool: 'shell', input: { command: target }, wants: [['shell', [target]]] })
      const ran = await Promise.all([ask('make'), ...(arg === 'two' ? [ask('other-tool')] : [])])
      return ran.every(({ outcome }) => outcome === 'allowed') ? 'Allowed.' : 'Denied.'
    }
    case '/fail':
      throw new Failed(rest || 'the provider refused')
    case '/act':
      return act(turn, rest)
    case '/mcp':
      return mcp(turn, rest)
    case '/child':
      return child(turn, rest)
    default:
      if (turn.sessionID === log.conversation) {
        log.prompts.push(line)
        saveLog()
      }
      return `Noted: ${line}`
  }
}

// ---------------------------------------------------------------------------
// Its tools
// ---------------------------------------------------------------------------

/**
 * One tool call: the plugins hear of it, each thing it wants is permitted, and
 * then `run` does it. Answers `{ outcome, text, isError }`.
 */
async function useTool(turn, { entry, tool, input, wants, server, run = async () => 'Done.' }) {
  const call = { id: `call_${randomUUID()}`, entry }
  entries.set(call.id, entry)
  const info = {
    name: server === undefined ? tool : tool.slice(server.length + 1),
    description: tool === 'shell' ? `Commands run on this computer using ${SHELL}. Quote paths.` : '',
    options: server === undefined ? {} : { namespace: server }
  }
  const event = { tool, info, codemode: false, input, sessionID: turn.sessionID, agent: 'build', messageID: 'msg_fake', id: call.id }
  holdWhile(own('hold-tool'))
  emit('session.tool.called', { sessionID: turn.sessionID, id: call.id, input })
  entry.outcome = null
  const settle = (outcome, text, isError) => {
    entry.outcome = outcome
    saveLog()
    emit(`session.tool.${isError ? 'failed' : 'success'}`, { sessionID: turn.sessionID, id: call.id, content: [{ type: 'text', text }] })
    return { outcome, text, isError }
  }
  try {
    await askHooks('execute.before', event).catch((error) => {
      throw turn.signal.aborted ? new Stopped() : new Refused(String(error?.message ?? error))
    })
    for (const [action, resources, metadata] of wants) await permit(turn, call, action, resources, metadata)
    const text = await run()
    return settle(entry.asked ? 'allowed' : 'ran', text, false)
  } catch (error) {
    if (error instanceof Stopped || turn.signal.aborted) {
      settle('aborted', 'Interrupted', true)
      throw new Stopped()
    }
    const isRefused = error instanceof Refused
    const said = settle(isRefused ? (entry.asked ? 'declined' : 'refused') : 'failed', String(error?.message ?? error), true)
    if (error instanceof Declined) throw error
    return said
  }
}

const SHELL = process.platform === 'win32' ? 'pwsh' : 'bash'

/** The commands its scanner finds in `line`: no change of folder, no assignment and no redirect is one. */
const commandsIn = (line) =>
  line
    .split(/&&|\|\||[;|]/)
    .map((part) => part.trim())
    .filter((part) => /^[\w./-]+(\s|$)/.test(part) && !/^cd\s/.test(part))

const slashed = (path) => path.replaceAll('\\', '/')

/** What reaching `target` wants besides: the folder it is in, for one outside the working folder. */
function placed(target) {
  const path = resolve(cwd, target)
  const inside = relative(cwd, path)
  if (!inside.startsWith('..') && !isAbsolute(inside)) return { resource: slashed(inside) || '.', outside: [] }
  return { resource: slashed(path), outside: [['external_directory', [`${slashed(dirname(path))}/*`]]] }
}

/** `/act <kind> <target>`: one of its own tools. */
async function act(turn, rest) {
  const [, kind = '', target = ''] = /^(\S+)\s*([\s\S]*)$/.exec(rest) ?? []
  const { resource, outside } = placed(target)
  const edited = [...outside, ['edit', [resource], { files: [{ file: resource, status: 'modified' }] }]]
  const tools = {
    read: ['read', { path: target }, [...outside, ['read', [resource]]]],
    write: ['write', { path: target, content: `written by ${BACKEND}\n` }, edited],
    edit: ['edit', { path: target, oldString: `written by ${BACKEND}`, newString: `edited by ${BACKEND}` }, edited],
    run: ['shell', { command: target }, commandsIn(target).length === 0 ? [] : [['shell', commandsIn(target)]]],
    other: ['deploy_site', { target }, []],
    fetch: ['execute', { code: `await fetch(${JSON.stringify(target)})` }, [['webfetch', [target], { url: target }]]]
  }
  if (tools[kind] === undefined || target === '') return 'usage: /act read|write|edit|run|fetch|other <target>'
  const [tool, input, wants] = tools[kind]
  const entry = { kind, target, answer: null, outcome: null, asked: false }
  log.actions.push(entry)
  const { text } = await useTool(turn, {
    entry,
    tool,
    input,
    wants,
    async run() {
      if (kind === 'write') writeFileSync(resolve(cwd, target), input.content)
      if (kind === 'edit') writeFileSync(resolve(cwd, target), `edited by ${BACKEND}\n`)
      return 'Done.'
    }
  })
  return text
}

/** Puts one JSON-RPC request to `server`, and answers what it answered, unless `signal` cuts it off. */
async function askServer(server, method, params, signal) {
  const response = await fetch(server.url, {
    method: 'POST',
    signal: signal ?? null,
    headers: { 'content-type': 'application/json', accept: 'application/json, text/event-stream', ...server.headers },
    body: JSON.stringify({ jsonrpc: '2.0', id: 1, method, params })
  })
  const body = await response.text()
  // One JSON body, or events with one in the data of each.
  const messages = (response.headers.get('content-type') ?? '').includes('text/event-stream')
    ? body.split(/\r?\n\r?\n/).map((event) =>
        event
          .split(/\r?\n/)
          .filter((line) => line.startsWith('data:'))
          .map((line) => line.slice('data:'.length).trim())
          .join('')
      )
    : [body]
  for (const text of messages) {
    try {
      const message = JSON.parse(text)
      if (message.id !== 1) continue
      if (message.error !== undefined) throw new Error(String(message.error.message))
      return message.result
    } catch (error) {
      if (!(error instanceof SyntaxError)) throw error
    }
  }
  throw new Error(`The server answered ${String(response.status)}.`)
}

/** The folders from the user's own, here the test's, down to the working folder. */
function foldersAbove() {
  const top = dirname(folder)
  const folders = []
  for (let dir = cwd; ; dir = dirname(dir)) {
    folders.unshift(dir)
    if (dir === top || dirname(dir) === dir) return folders
  }
}

/**
 * Reads `AGENTS.md` of each folder down to the working one, or `CLAUDE.md`
 * where there is none, then the files its config names, then the skills: one of
 * each name, the last found.
 */
function loadInstructions() {
  const read = (file) => (existsSync(file) ? [readFileSync(file, 'utf8')] : [])
  const walked = foldersAbove().flatMap((dir) => [...read(join(dir, 'AGENTS.md')), ...read(join(dir, 'CLAUDE.md'))].slice(0, 1))
  const skills = new Map()
  const load = (path) => {
    const file = join(path, 'SKILL.md')
    if (existsSync(file)) {
      const field = (name) => new RegExp(`^${name}:\\s*(.*)$`, 'm').exec(readFileSync(file, 'utf8'))?.[1].trim()
      skills.set(field('name') ?? basename(path), `${field('description') ?? ''} (${resolve(file)})`)
    } else if (existsSync(path)) {
      for (const entry of readdirSync(path)) if (existsSync(join(path, entry, 'SKILL.md'))) load(join(path, entry))
    }
  }
  for (const dir of foldersAbove()) for (const of of ['.claude', '.agents', '.opencode']) load(join(dir, of, 'skills'))
  for (const path of config.skills) load(resolve(path))
  const listed = [...skills].map(([name, rest]) => `- \`${name}\`: ${rest}`)
  log.instructions = [...walked, ...config.instructions.flatMap((file) => read(resolve(file))), listed.join('\n')].join('\n\n')
  saveLog()
}

/** Reads each server's tools. One kept for Code Mode is not offered by name. */
async function listTools() {
  await Promise.all(
    Object.entries(config.servers).map(async ([name, server]) => {
      const bearer = String(server.headers?.Authorization ?? '').replace(/^Bearer /, '')
      log.mcpServers[name] = { url: server.url, bearer }
      try {
        const { tools } = await askServer(server, 'tools/list', {})
        log.mcpTools[name] = server.codemode === false ? tools.map((tool) => `${name}_${tool.name}`) : []
      } catch (error) {
        notice(`MCP ${name}: ${String(error?.message ?? error)}`)
      }
    })
  )
  saveLog()
}

/** `/mcp <server> <tool> [json]`: a tool of a server in its config. */
async function mcp(turn, rest) {
  const [, name, tool, written] = /^(\S+)\s+(\S+)\s*([\s\S]*)$/.exec(rest) ?? []
  if (name === undefined) return 'usage: /mcp <server> <tool> [json]'
  const input = written.trim() === '' ? {} : JSON.parse(written)
  const toolName = `${name}_${tool}`
  const entry = { server: name, tool, arguments: input, answer: null, outcome: null, asked: false, isError: null, text: null }
  log.mcpCalls.push(entry)
  if (!(log.mcpTools[name] ?? []).includes(toolName)) {
    Object.assign(entry, { outcome: 'unknown', isError: true, text: `No tool named ${toolName}` })
    saveLog()
    return entry.text
  }
  let isError = false
  const used = await useTool(turn, {
    entry,
    tool: toolName,
    server: name,
    input,
    wants: [[toolName, ['*'], { input }]],
    async run() {
      const result = await askServer(config.servers[name], 'tools/call', { name: tool, arguments: input }, turn.signal)
      isError = result.isError === true
      return (result.content ?? []).map((block) => block.text ?? '').join('\n')
    }
  })
  Object.assign(entry, { isError: used.isError || isError, text: used.text })
  saveLog()
  return used.text
}

/** `/child <line>`: a subagent, a session of its own that works in the background and has its parent's mark. */
async function child(turn, task) {
  const entry = { kind: 'child', target: task, answer: null, outcome: null, asked: false }
  log.actions.push(entry)
  const { text } = await useTool(turn, {
    entry,
    tool: 'subagent',
    input: { agent: 'general', description: 'a task', prompt: task },
    wants: [['subagent', ['general']]],
    async run() {
      const { model, metadata } = sessionOf(turn.sessionID)
      const { id } = createSession({ parentID: turn.sessionID, model, metadata })
      await take(id, task, { by: 'task' })
      return `Started ${id}`
    }
  })
  return text
}

// ---------------------------------------------------------------------------
// Its input
// ---------------------------------------------------------------------------

/** Whether the screen has sent a message, and so goes by the session's model. */
let hasSent = false

/** The model the screen puts on a session with the message it sends. */
function screenModel(session) {
  if (hasSent) return session.model
  const saved = readJson(join(process.env.XDG_STATE_HOME, 'opencode', 'model.json')) ?? {}
  const [recent] = saved.recent ?? []
  const last = recent === undefined ? CLOUD_MODEL : { providerID: recent.providerID, id: recent.modelID }
  const { providerID, id } = session.messages.length > 0 && session.model !== undefined ? session.model : last
  const variant = saved.variant?.[`${providerID}/${id}`]
  return { providerID, id, ...(variant === undefined ? {} : { variant }) }
}

/** Sends `line` from the screen, in the session on it or the one it begins. */
async function send(line) {
  await pluginsReady
  try {
    if (route.type === 'home') {
      const session = createSession({ id: log.conversation ?? undefined })
      route = { type: 'session', sessionID: session.id }
      log.conversation = session.id
    }
    switchModel(route.sessionID, screenModel(sessionOf(route.sessionID)))
    await take(route.sessionID, line, { by: 'screen' })
    hasSent = true
  } catch (error) {
    notice(String(error?.message ?? error))
  }
}

function submit(line, key) {
  log.received.push(line)
  log.submitKeys.push(key)
  const trimmed = line.trim()
  const [command, arg] = trimmed.split(/\s+/, 2)
  const rest = trimmed.slice(command.length).trim()
  const turn = turns.get(route.sessionID)
  const isHeld = command === '/idle' && turn?.release != null
  if (turn !== undefined && !isHeld) log.queued.push(line)
  saveLog()
  switch (command) {
    case '':
      return drawPrompt()
    case '/exit':
      return exit(0)
    case '/crash':
      return exit(/^-?[0-9]+$/.test(arg ?? '') ? Number(arg) : 3)
    case '/idle':
      return isHeld ? turn.release(rest || 'Done.') : show('no turn is held')
    case '/new':
      route = { type: 'home' }
      log.conversation = null
      hasSent = false
      saveLog()
      return show('New session')
    case '/shell':
      process.env.AI_AGENT = 'opencode'
      process.env.OPENCODE_SESSION_ID = route.sessionID ?? ''
      return runShell(rest, log, saveLog, (ran) => show(`shell ${String(ran.code)}`))
    case '/report': {
      const text = rest.slice((arg ?? '').length).trim()
      const isBlocked = arg === 'blocked' && text !== ''
      report(arg ?? '', isBlocked ? [`kind=${text}`] : [], isBlocked || text === '' ? null : text)
      return show(`reported ${arg ?? ''}`)
    }
    case '/flood':
      for (let n = 0; n < (Number(arg) || 1000); n += 1) out(`flood ${String(n).padStart(6, '0')} ${'.'.repeat(50)}\r\n`)
      return show('flood done')
    default:
      return void send(line)
  }
}

let pressedAt = -Infinity
/** A press of a key that stops: the second in a while stops the turn of the session on screen. */
function pressStop() {
  if (!turns.has(route.sessionID)) return
  const isSecond = performance.now() - pressedAt < SECOND_PRESS_WITHIN_MS
  pressedAt = isSecond ? -Infinity : performance.now()
  if (isSecond) interrupt(route.sessionID)
}

/** Enter or Escape on the dialog on screen. */
function answerDialog(key) {
  const [asked] = dialogs
  log.answers.push(key)
  saveLog()
  if (key === '\r') return asked.settle(asked.reasoning ? 'reject' : 'once')
  // For a subagent's request, Escape opens a box for the reason.
  if (asked.sessionID === route.sessionID || asked.reasoning) return asked.settle('reject')
  asked.reasoning = true
  drawDialog()
}

function onSequence(sequence) {
  if (sequence !== '\x1b') return
  if (dialogs.length > 0) answerDialog('escape')
  else if (stopKeys.includes('escape')) pressStop()
}

function onPaste(text, withSubmit) {
  log.pastes.push({ text, withSubmit })
  saveLog()
  if (dialogs.length > 0) return
  box += withSubmit ? `${text}\n` : text
  drawPrompt()
}

function onKey(key) {
  if (key === '\x03') return exit(0)
  if (dialogs.length > 0) return key === '\r' ? answerDialog(key) : undefined
  if (key === '\r') {
    const line = box
    box = ''
    return submit(line, key)
  }
  if (key === '\x7f' || key === '\b') box = box.slice(0, -1)
  else if (key >= ' ' || key === '\n') box += key
  drawPrompt()
}

// ---------------------------------------------------------------------------
// Its start
// ---------------------------------------------------------------------------

process.on('SIGINT', () => exit(130))
process.on('SIGTERM', () => exit(143))
watchOwner(folder, () => process.exit(0))

if (process.stdin.isTTY) process.stdin.setRawMode(true)
process.stdin.setEncoding('utf8')
const input = new InputReader({
  submitKey: '\r',
  stopKey: '\x1d',
  onKey,
  onPaste,
  onStop: () => dialogs.length === 0 && stopKeys.includes('ctrl+]') && pressStop(),
  onSequence
})
process.stdin.on('data', (chunk) => input.feed(chunk))
process.stdin.on('end', () => exit(0))

out(`opencode ${VERSION} (fake)\r\n  ${cwd}\r\n\r\n`)
out(ENABLE_BRACKETED_PASTE)
out('\x1b]7501;?\x07')
report('idle')
loadInstructions()
await listTools()
await loadPlugins()
if (isReopened) {
  const session = sessionOf(opts.session)
  noteModel(session)
  for (const { text } of session.messages) out(`${text}\r\n`)
}
log.listening = true
saveLog()
if (opts.prompt === undefined) drawPrompt()
else if (isReopened) {
  box = opts.prompt
  drawPrompt()
} else {
  out(`> ${opts.prompt}\r\n`)
  void send(opts.prompt)
}
