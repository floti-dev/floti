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
// - `models` prints a model a line (`fake-models`, else one of the cloud's) and
//   `auth list --format json` who is signed in (`fake-auth.json`, else nobody).
//   Either starts the user's plugins and tool servers unless its config names
//   OpenCode's own plugins alone, and without `--standalone` leaves the shared
//   background service running with that config, so it refuses to run without
//   either.
// - `auth login` asks for a key in its terminal, keeps none of it, and then
//   lists the models of `fake-provider-models` and a sign-in for them, with its
//   database written, as a provider connected there does.
// - `service start`, and a start without `--standalone`, look for turns that
//   have not ended, as its background service does when it starts. A session
//   that is marked (`metadata.codemodeAgent`) is closed. The turn of any other
//   is taken up there, with none of the launch's rules: a line of
//   `taken-up.log`.
//
// - `serve --stdio --port 0` answers what its sessions are and what was said in
//   them, for as long as its input is open, to who has the password it was given.
//   It refuses to run with anything of the user's, or in a folder with something
//   in it, and is asked for nothing else: each address is a line of
//   `fake-asks.log`. With `serve-strange` in the folder it answers in a shape of
//   its own. As it ends it adds the line `ended`.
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
// - A model with no effort chosen is told of with the effort `default`, which no
//   subagent may be given. A plugin's text that comes during a turn is one more
//   request in it.
// - A closed session refuses every message.
// - A plugin may give a request another model of the same provider. With one of
//   another provider the turn fails, and nothing is sent.
// - A message a plugin throws at is not sent and stays in the box, and the
//   screen does not say why. Was it the first, the next one begins a session of
//   the screen's own. `/compact` is no message: only the model of its request
//   passes the plugins.
// - A session's first message has a title made, by a small model of the same
//   provider. That one, a summary's and a subagent's go to the model the config
//   has for them (`agents.<name>.model`), and a subagent's before that to the
//   one its call names, which `/child` has the cloud's. A summary with none, or
//   with one the plugins move to another provider, goes to the session's.
// - It asks a tool server what it is (`server/discover`), and where that is not
//   known there begins with `initialize`, before it lists its tools. A turn
//   does not wait for one that is late: while `hold-mcp` is in the folder every
//   server is `pending`, and a request has none of its tools.
// - A server's tool runs inside a script, a call of `execute`, but for one with
//   `codemode: false`. The plugins hear of both calls, and what is asked for the
//   inner one names the script's.
// - A turn on a model of a provider its config gives (`providers`) is asked of
//   that provider's address, with its key, as a chat completion with the tool
//   servers' tools. Each call of the model's is carried out as `/mcp` does, and
//   the run log has each request under `asked`. A variant's `body` and
//   `reasoningEffort` go with the request.
// - With `no-plugins` in the folder it loads none, and says nothing of it.
// - With `no-create` there a plugin can make no session.
// - Of skills with one name it has the last it found, a configured folder's
//   before those it walks to, and it reads a file of instructions once.
// - It asks nothing before a command line with no command in it, such as a lone
//   redirect, nor before a tool of another plugin.
// - Down and Enter in its dialog is "Always allow", kept for the project in
//   `data/opencode/saved.json`, for what it asks by itself. That settles what
//   its config would ask, before the plugins hear of it. A request that goes
//   with its turn is told of to nobody.
// - Two Escapes in one write are no key, and a Stop takes two presses. It stops
//   the session on screen and none of its children.
//
// Its log holds no token and none of its own variables, as a config may have a
// secret in it. The address it gives for each server is one of its own, which
// passes what a test asks on to the server with the launch's token.
//
// The path of a picture that is pasted by itself becomes `[Image 1]`, and goes
// with the message as a file.
//
// What is typed at its prompt, once Enter submits it:
//
//   /exit, /crash [code]
//   /busy <ms>|hold  a turn that lasts, until `/idle [text]` ends it
//   /wait [two|unhooked]  asks before a command, before two, or before one it
//                  does not tell its plugins of
//   /act <kind> <target>  one of its own tools: read, write, edit, run, fetch,
//                  or `other`, a tool of another plugin
//   /fail <why>    a turn that fails
//   /mcp <server> <tool> [json]  a tool of a server in its config
//   /child <line>  a subagent, which takes the line as its task. Its report, a
//                  message that is not the user's, begins a turn of a while
//   /compact       has the session summed up
//   /task command <name>, /task end <name>  a command that goes on in the
//                  background, and its end, which begins a turn as a report does
//   /undo, /redo   takes back the last message with what came after it, and
//                  brings it back. The next message makes it final
//   /new           another session with the next message
//   /models <provider>/<model>  the model of the session on screen, as picked there
//   /shell <line>, /report <state> [text], /flood [n]
//   anything else  a prompt: a turn, recorded and answered

import childProcess from 'node:child_process'
import { createHash, randomUUID } from 'node:crypto'
import { EventEmitter } from 'node:events'
import { appendFileSync, existsSync, mkdirSync, readFileSync, readdirSync, realpathSync, writeFileSync } from 'node:fs'
import http from 'node:http'
import { syncBuiltinESMExports } from 'node:module'
import { basename, dirname, extname, isAbsolute, join, relative, resolve } from 'node:path'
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
/** The efforts each model has. */
const VARIANTS = ['minimal', 'low', 'medium', 'high', 'xhigh', 'max']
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
  commands: ['service', 'models', 'auth', 'serve'],
  options: {
    '--version': { key: 'version', arity: 'flag' },
    '-v': { key: 'version', arity: 'flag' },
    '--format': { key: 'format', arity: 'value' },
    '--standalone': { key: 'standalone', arity: 'flag' },
    '--stdio': { key: 'stdio', arity: 'flag' },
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

if (parsed.command === 'auth' && parsed.rest[0] === 'login') {
  out('Paste the key: ')
  await new Promise((resolve) => process.stdin.once('data', resolve))
  const offered = holds('fake-provider-models') ? readFileSync(own('fake-provider-models'), 'utf8') : ''
  if (offered !== '') writeFileSync(own('fake-models'), offered)
  writeFileSync(own('fake-auth.json'), '[{"id":"openrouter","connections":[{"type":"credential"}]}]')
  mkdirSync(dirname(process.env.OPENCODE_DB), { recursive: true })
  appendFileSync(process.env.OPENCODE_DB, 'connected\n')
  process.exit(0)
}

if (parsed.command === 'models' || parsed.command === 'auth') {
  const { plugins, automations } = JSON.parse(process.env.OPENCODE_CONFIG_CONTENT ?? '{}')
  if (!argv.includes('--standalone')) fail('Error: a question would leave the shared service running with its config')
  if (automations !== false || plugins?.[0] !== '-*') fail('Error: a question would start what is the user\'s')
  if (process.env.OPENCODE_DISABLE_MODELS_FETCH !== '1') fail('Error: a question would reach the network')
  const [name, none] = parsed.command === 'models' ? ['fake-models', `${CLOUD_MODEL.providerID}/${CLOUD_MODEL.id}`] : ['fake-auth.json', '[]']
  out(`${holds(name) ? readFileSync(own(name), 'utf8') : none}\n`)
  process.exit(0)
}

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
/** Stores a session, by which what stands for its database changes too. */
function store(session) {
  session.updated = Math.max(Date.now(), (session.updated ?? 0) + 1)
  writeJsonAtomically(sessionFile(session.id), session)
  mkdirSync(dirname(process.env.OPENCODE_DB), { recursive: true })
  appendFileSync(process.env.OPENCODE_DB, '.')
}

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

const infoOf = ({ id, parentID, title, agent, model, metadata, directory, created, updated, revert }) => ({
  id,
  ...(parentID === undefined ? {} : { parentID }),
  title,
  agent,
  model: model && { ...model, variant: model.variant ?? 'default' },
  metadata,
  location: { directory },
  time: { created, updated },
  ...(revert === undefined ? {} : { revert })
})

/** What is wrong with the lists of the server, by a word in `serve-fault`: `loops`, `cursor`, `row`, `page`, `silent` or `other`. */
const fault = () => (holds('serve-fault') ? readFileSync(own('serve-fault'), 'utf8').trim() : '')

/** One page of `items`: `limit` of them from the place a cursor names. */
function pageOf(items, query) {
  const from = Number(Buffer.from(query.get('cursor') ?? '', 'base64').toString() || 0)
  const data = items.slice(from, from + Number(query.get('limit') ?? 50))
  const cursorAt = (at) => Buffer.from(String(at)).toString('base64')
  // One place leads to the other, and back.
  if (fault() === 'loops') return { data: items.slice(0, 1), cursor: { next: cursorAt(from === 1 ? 2 : 1) } }
  if (fault() === 'cursor') return { data, cursor: { next: 1 } }
  return { data, cursor: { next: data.length === 0 ? null : cursorAt(from + data.length) } }
}

/** What the server answers at `url`: a status and what it says. */
function served(url) {
  const { pathname, searchParams: query } = new URL(url, 'http://localhost')
  if (query.has('cursor') && query.has('order')) return [400, { message: 'a cursor has its order' }]
  if (holds('serve-strange')) return [200, { sessions: [] }]
  if (pathname === '/api/session') {
    const sessions = allSessions().sort((a, b) => b.updated - a.updated).map(infoOf)
    // One that says nothing Floti knows, in place of the latest.
    if (fault() === 'row') sessions[0] = { title: 'strange' }
    return [200, pageOf(sessions, query)]
  }
  const [, id, messages] = /^\/api\/session\/([^/]+)(\/message)?$/.exec(pathname) ?? []
  if (id === undefined) return [500, { message: 'the fake is asked for sessions alone' }]
  const session = stored(id)
  if (session === undefined) return [404, { message: 'Session not found' }]
  if (fault() === 'other') return [200, { data: { ...infoOf(session), id: 'ses_other' } }]
  if (fault() === 'page' && query.has('cursor')) return [500, { message: 'no more of it' }]
  return [200, messages === undefined ? { data: infoOf(session) } : pageOf(session.messages, query)]
}

if (parsed.command === 'serve') {
  const { OPENCODE_PASSWORD: password = '', OPENCODE_CONFIG_DIR: configDir = '' } = process.env
  const isSet = (name) => process.env[`OPENCODE_${name}`] === '1'
  if (!argv.includes('--stdio') || argv[argv.indexOf('--port') + 1] !== '0') fail('Error: a server for a reader runs with --stdio, on a port of its own')
  if (password.length < 32) fail('Error: a server needs a password')
  if (configDir === '' || readdirSync(configDir).length > 0) fail("Error: a server would read the user's config")
  if (readdirSync(process.cwd()).length > 0) fail('Error: a server would read a project')
  if (!['CONFIG_PROJECT_DISABLE', 'DISABLE_CLAUDE_CODE', 'DISABLE_MODELS_FETCH', 'DISABLE_AUTOUPDATE'].every(isSet)) {
    fail("Error: a server would read what is the user's, or reach the network")
  }
  if (process.env.OPENCODE_CONFIG_CONTENT !== '{"automations":false}') fail("Error: a server would run the user's automations")
  const sign = `Basic ${Buffer.from(`opencode:${password}`).toString('base64')}`
  const server = http.createServer((request, response) => {
    appendFileSync(own('fake-asks.log'), `GET ${request.url}\n`)
    if (fault() === 'silent') return
    const [status, said] = request.headers.authorization === sign ? served(request.url) : [401, {}]
    response.writeHead(status, { 'content-type': 'application/json' }).end(JSON.stringify(said))
  })
  await new Promise((listening) => server.listen(0, '127.0.0.1', listening))
  out(`${JSON.stringify({ url: `http://127.0.0.1:${String(server.address().port)}` })}\n`)
  watchOwner(folder, () => process.exit(0))
  process.stdin.on('end', () => {
    appendFileSync(own('fake-asks.log'), 'ended\n')
    process.exit(0)
  })
  process.stdin.resume()
  await new Promise(() => {})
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
/** The user's config, the file `OPENCODE_CONFIG` names and the project's, then the one given inline. */
const configs = [
  readJson(join(process.env.XDG_CONFIG_HOME, 'opencode', 'opencode.json')) ?? {},
  (process.env.OPENCODE_CONFIG && readJson(process.env.OPENCODE_CONFIG)) || {},
  readJson(join(cwd, 'opencode.json')) ?? {},
  given('OPENCODE_CONFIG_CONTENT')
].map(filled)
const config = {
  automations: configs.map((one) => one.automations).findLast((value) => value !== undefined) ?? true,
  permissions: configs.flatMap((one) => one.permissions ?? []),
  plugins: configs.flatMap((one) => one.plugins ?? []),
  servers: Object.assign({}, ...configs.map((one) => one.mcp?.servers ?? {})),
  instructions: configs.flatMap((one) => one.instructions ?? []),
  skills: configs.flatMap((one) => one.skills ?? []),
  agents: Object.assign({}, ...configs.map((one) => one.agents ?? {})),
  providers: Object.assign({}, ...configs.map((one) => one.providers ?? {}))
}

/** The model `<provider>/<model>#<effort>` names, if any. */
function modelNamed(text) {
  const [, providerID, id, variant] = /^([^/]+)\/([^#]+)(?:#(.+))?$/.exec(text ?? '') ?? []
  return providerID === undefined ? undefined : { providerID, id, ...(variant === undefined ? {} : { variant }) }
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
  // Every title asked for, with the session it is of and the model that made it, or none.
  titles: [],
  // Every summary, likewise.
  summaries: [],
  // Every text a plugin put in a session.
  synthetic: [],
  // Every message that was refused, and why.
  refused: [],
  // The session of each turn that was stopped.
  stopped: [],
  launchDir: (process.env.FLOTI_LAUNCH_DIR ?? '').trim() || null,
  hooks: [],
  screen: null,
  actions: [],
  mcpCalls: [],
  mcpTools: {},
  // The models its providers have, and each request put to one.
  offered: Object.entries(config.providers).flatMap(([providerID, { models = {} }]) =>
    Object.entries(models).map(([id, model]) => ({ providerID, id, ...model }))
  ),
  asked: [],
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
/** What the plugins change of its tools. */
const transforms = []

/** The servers' tools a request shows the model whole, for the scripts it writes: those a plugin pins. */
function pinnedTools() {
  const tools = Object.values(log.mcpTools)
    .flat()
    .map((id) => ({ id, options: {} }))
  const editor = { list: () => tools, update: (id, apply) => apply(tools.find((tool) => tool.id === id)) }
  for (const change of transforms) change(editor)
  return tools.filter(({ options }) => options.codemode?.pinned === true).map(({ id }) => id)
}
let pluginsAreReady
const pluginsReady = new Promise((ready) => {
  pluginsAreReady = ready
})

/** Tells every plugin that listens of `type`, and answers what a message made of it is called. */
function emit(type, data) {
  const id = randomUUID()
  for (const heard of listeners) heard({ id: `evt_${id}`, created: Date.now(), type, data })
  return `msg_${id}`
}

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

function createSession({ id = `ses_${randomUUID().replaceAll('-', '')}`, agent = 'build', model, metadata, parentID }) {
  const there = stored(id)
  if (there !== undefined) return there
  const session = { id, parentID, title: 'New session', agent, model, metadata, directory: cwd, claimed: false, messages: [], created: Date.now() }
  store(session)
  emit('session.created', { sessionID: id, parentID, title: session.title, agent, model, metadata })
  noteModel(session)
  return session
}

/** What each server says of itself. */
const serverStates = new Map()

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
      await permit(turn, { id: source.id, entry: entries.get(source.id) ?? {}, isPlugins: true }, action, resources, metadata)
    },
    async reply({ requestID, decision, message }) {
      const asked = dialogs.find((one) => one.id === requestID)
      if (asked === undefined) throw new Error(`Permission request not found: ${requestID}`)
      asked.settle(decision, message)
    }
  },
  tool: {
    hook: hookOn(['execute.before', 'execute.after']),
    async transform(change) {
      transforms.push(change)
    }
  },
  mcp: {
    list: async () => ({
      data: Object.keys(config.servers).map((name) => ({ name, status: { status: serverStates.get(name) ?? 'pending' } }))
    })
  },
  agent: {
    list: async () => ({
      data: ['build', 'general'].map((id) => ({ id, model: modelNamed(config.agents[id]?.model), permissions: config.permissions }))
    })
  },
  command: { list: async () => ({ data: [{ name: 'review', description: 'Review the changes' }] }) },
  model: {
    list: async () => ({
      data: [
        ...log.offered,
        ...allSessions().flatMap(({ model }) =>
          model === undefined || config.providers[model.providerID] !== undefined
            ? []
            : [{ providerID: model.providerID, id: model.id, limit: { context: 200_000, output: 32_000 }, variants: VARIANTS.map((id) => ({ id })) }]
        )
      ]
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
    async create(input) {
      if (holds('no-create')) throw new Error('no room for a session')
      return infoOf(createSession(input))
    },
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
      const id = await take(sessionID, text, { by: 'plugin', metadata })
      return { id, sessionID, type: 'user', payload: { text, metadata } }
    },
    interrupt: async ({ sessionID }) => ({ interrupted: interrupt(sessionID) }),
    async synthetic({ sessionID, text, description, resume = true }) {
      if (resume) throw new Error('the fake begins no turn for a text of a plugin')
      sessionOf(sessionID)
      log.synthetic.push({ sessionID, text, description })
      saveLog()
      const message = { id: `msg_${randomUUID()}`, type: 'synthetic', text, description }
      emit('session.inbox.enqueued', { sessionID, inboxID: message.id, item: { type: 'synthetic', payload: { text, description } }, delivery: 'steer' })
      const running = turns.get(sessionID)
      // The model answers what comes during a turn.
      if (running !== undefined) return void running.steering.push({ message, by: 'plugin' })
      deliver(sessionID, message)
    },
    async context({ sessionID }) {
      const { messages, revert } = sessionOf(sessionID)
      const last = messages.findLastIndex(({ type }) => type === 'compaction')
      const undone = messages.findIndex(({ id }) => id === revert?.messageID)
      return messages.slice(Math.max(last, 0), undone < 0 ? undefined : undone)
    }
  }
})

/** Loads each plugin its config names. One that cannot be is told of, and the rest go on. */
async function loadPlugins() {
  for (const { package: path, options } of holds('no-plugins') ? [] : config.plugins) {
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
  const words = asked.reasoning ? 'Tell OpenCode what to do differently' : ['once', 'always', 'reject'].map((one) => `${one === asked.choice ? ' >' : '  '} ${one}`).join('\n')
  out(`\r\nPermission required: ${asked.action} ${asked.resources.join(', ')}\r\n${words.replaceAll('\n', '\r\n')}`)
}

/** Asks a person, and answers what they decided. A Stop of the turn closes it. */
function askPerson({ sessionID, action, resources, save, source, message, signal, isUntold }) {
  const id = `per_${randomUUID()}`
  if (!isUntold) emit('permission.asked', { id, sessionID, action, resources, save, source, message })
  return new Promise((decided) => {
    const asked = { id, sessionID, action, resources, reasoning: false, choice: 'once' }
    asked.settle = (decision, isGone = false) => {
      const at = dialogs.indexOf(asked)
      if (at < 0) return
      dialogs.splice(at, 1)
      if (decision === 'always') saveRules(action, save ?? [])
      if (!isUntold && isGone !== true) emit('permission.replied', { sessionID, requestID: id, reply: decision })
      if (dialogs.length === 0) report(isWorking() ? 'working' : 'idle')
      else drawDialog()
      decided(decision)
    }
    signal.addEventListener('abort', () => asked.settle('reject', true))
    dialogs.push(asked)
    if (dialogs.length === 1) drawDialog()
    report('blocked', ['kind=permission'], `${action} ${resources.join(', ')}`)
  })
}

const matches = (pattern, text) =>
  new RegExp(`^${pattern.replace(/[.+^${}()|[\]\\]/g, '\\$&').replaceAll('*', '.*')}$`, 's').test(text)

/** What was allowed for good, in every project. */
const savedFile = join(process.env.XDG_DATA_HOME, 'opencode', 'saved.json')
const savedRules = () => (readJson(savedFile) ?? []).filter((rule) => rule.project === cwd)
function saveRules(action, resources) {
  writeJsonAtomically(savedFile, [...(readJson(savedFile) ?? []), ...resources.map((resource) => ({ project: cwd, action, resource }))])
}

/** A call that was refused, by a rule or by a person. */
class Refused extends Error {}
/** A person's no to a call of the session on screen, which ends its turn. */
class Declined extends Refused {}
/** The turn was stopped. */
class Stopped extends Error {}
/** The turn failed, as one whose provider answers with an error does. */
class Failed extends Error {}

/** Whether `call` may do `action` to `resources`: the config's rules and what was saved, then the plugins', then a person. */
async function permit(turn, call, action, resources, metadata) {
  const ruleFor = (rules, resource) => rules.findLast((rule) => matches(rule.action, action) && matches(rule.resource, resource))
  const effectOf = (resource) => {
    const effect = ruleFor(config.permissions, resource)?.effect ?? 'allow'
    return effect === 'ask' && ruleFor(savedRules(), resource) !== undefined ? 'allow' : effect
  }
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
  const decision = await askPerson({ ...event, save: call.isPlugins ? undefined : resources, signal: turn.signal, isUntold: call.isUntold })
  if (turn.signal.aborted) throw new Stopped()
  if (decision === 'reject') throw new (turn.sessionID === route.sessionID ? Declined : Refused)('The user rejected this.')
}

// ---------------------------------------------------------------------------
// Turns
// ---------------------------------------------------------------------------

/** What a subagent's report to its parent begins with. */
const REPORT = '<background-result'
/** How long the turn takes that one begins. */
const REPORT_TURN_MS = 300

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
async function take(sessionID, text, { by, metadata = {}, files, description }) {
  const refuse = (error, shown = error) => {
    log.refused.push({ text, by, why: String(error?.message ?? error) })
    saveLog()
    throw shown
  }
  if (sessionOf(sessionID).metadata?.codemodeAgent?.closed === true) {
    refuse(new Error(`Session is closed and read-only: ${sessionID}`))
  }
  const type = text.startsWith(REPORT) ? 'synthetic' : 'user'
  try {
    if (type === 'user') await askHooks('prompt', { sessionID, text, metadata })
  } catch (error) {
    refuse(error, new Error('UnexpectedStatus: 500'))
  }
  settleUndo(sessionID)
  const payload = { text, files, description, metadata }
  const message = { id: `msg_${randomUUID()}`, type, ...payload }
  emit('session.inbox.enqueued', { sessionID, inboxID: message.id, item: { type, payload }, delivery: 'steer' })
  const running = turns.get(sessionID)
  if (running === undefined) void runTurn(sessionID, { message, by })
  else running.steering.push({ message, by })
  return message.id
}

/** Puts a message in its session, as the model comes to it, and answers the session. */
function deliver(sessionID, message) {
  const session = change(sessionID, ({ messages }) => messages.push({ ...message, time: { created: Date.now() } }))
  emit('session.inbox.delivered', { sessionID, inboxID: message.id })
  return session
}

/** Takes back the last message of the session on screen, or brings back what was. */
function undo(isRedo) {
  const { sessionID } = route
  const messageID = sessionOf(sessionID).messages.findLast(({ type }) => type === 'user')?.id
  change(sessionID, (session) => (session.revert = isRedo ? undefined : { messageID }))
  if (isRedo) emit('session.revert.cleared', { sessionID })
  else emit('session.revert.staged', { sessionID, revert: { messageID } })
  show(isRedo ? 'Brought back' : 'Taken back')
}

/** Makes what was taken back of a session final. */
function settleUndo(sessionID) {
  const to = stored(sessionID).revert?.messageID
  if (to === undefined) return
  change(sessionID, (session) => {
    session.messages.splice(session.messages.findIndex(({ id }) => id === to))
    delete session.revert
  })
  emit('session.revert.committed', { sessionID, to })
}

/** Has the model for `kind` of request, `asked` unless a plugin gives another, noted in `made`. Answers whether there is one. */
async function askAside(sessionID, kind, asked, made) {
  const { providerID, id } = asked
  const { model } = await askHooks('experimental.model.resolve', { sessionID, agent: kind, kind, model: { providerID, id } })
  const isMade = model.providerID === providerID
  made.push({ sessionID, model: isMade ? `${model.providerID}/${model.id}` : null })
  saveLog()
  if (!isMade) notice(`Model unavailable: ${model.providerID}/${model.id}`)
  return isMade
}

/** Has the title of a session made, as its first turn begins. */
const entitle = (sessionID, chosen) =>
  askAside(sessionID, 'title', modelNamed(config.agents.title?.model) ?? { providerID: chosen.providerID, id: 'small' }, log.titles)

/** Has a session summed up, on the model its config has for that where there is one to be had, else its own. */
async function compact(sessionID) {
  await pluginsReady
  const own = sessionOf(sessionID).model ?? CLOUD_MODEL
  const { model: context } = await askHooks('experimental.model.resolve', { sessionID, agent: 'build', kind: 'primary', model: own })
  const named = modelNamed(config.agents.compaction?.model)
  let model = context
  if (named !== undefined) {
    const { providerID, id } = named
    const given = (await askHooks('experimental.model.resolve', { sessionID, agent: 'compaction', kind: 'compaction', model: { providerID, id } })).model
    if (given.providerID === providerID) model = given
  }
  if (model.providerID !== own.providerID) return notice(`Model unavailable: ${model.providerID}/${model.id}`)
  log.summaries.push({ sessionID, model: `${model.providerID}/${model.id}` })
  saveLog()
  const summary = 'What there was.'
  const id = emit('session.compaction.ended', { sessionID, text: summary, tokens: 100 })
  change(sessionID, ({ messages }) => messages.push({ id, type: 'compaction', status: 'completed', summary, time: { created: Date.now() } }))
  show('Compacted')
}

/** One turn: the message it began with, and each that joined it. */
async function runTurn(sessionID, first) {
  const stop = new AbortController()
  const turn = { sessionID, steering: [], stop, signal: stop.signal, release: null, usingTool: false }
  turns.set(sessionID, turn)
  change(sessionID, (session) => (session.claimed = true))
  emit('session.execution.started', { sessionID })
  report('working')
  if (!holds('hold-mcp')) await connected
  let ending = 'succeeded'
  let failure
  for (let next = first; next !== undefined; next = turn.steering.shift()) {
    const { text } = next.message
    const { model: chosen } = deliver(sessionID, next.message)
    const request = { sessionID, agent: 'build', kind: 'primary', model: chosen ?? CLOUD_MODEL }
    const isUsers = ({ type }) => type === 'user'
    if (isUsers(next.message) && sessionOf(sessionID).messages.filter(isUsers).length === 1) await entitle(sessionID, request.model)
    const { model } = await askHooks('experimental.model.resolve', { ...request })
    if (model.providerID !== request.model.providerID) {
      notice(`Model unavailable: ${model.providerID}/${model.id}`)
      ending = 'failed'
      break
    }
    const isMain = sessionID === log.conversation
    log.turns.push({
      sessionID,
      text,
      by: next.by,
      model: `${model.providerID}/${model.id}`,
      effort: model.variant ?? null,
      pinned: pinnedTools()
    })
    if (isMain && next !== first) log.joined.push(text)
    // Those of a request are the ones that are there as it goes out.
    turn.tools = structuredClone(log.mcpTools)
    saveLog()
    const assistantMessageID = `msg_${randomUUID()}`
    const answer = { id: assistantMessageID, type: 'assistant', agent: 'build', model, content: [], time: { created: Date.now() } }
    turn.answer = answer
    emit('session.step.started', { sessionID, assistantMessageID, agent: 'build', model })
    const kept = () => change(sessionID, ({ messages }) => messages.push(answer))
    try {
      const said = await perform(turn, text)
      const tokens = { input: 1000, output: 20, reasoning: 0, cache: { read: 200, write: 0 } }
      answer.content.push({ type: 'text', text: said })
      kept(Object.assign(answer, { tokens, cost: 0, finish: 'stop' }))
      emit('session.text.ended', { sessionID, assistantMessageID, ordinal: 0, text: said })
      if (sessionID === route.sessionID) show(said)
      emit('session.step.ended', { sessionID, assistantMessageID, tokens, cost: 0, finish: 'stop' })
    } catch (error) {
      answer.error = error instanceof Failed ? { type: 'unknown', message: error.message } : { type: 'aborted', message: 'Interrupted' }
      kept()
      emit('session.step.failed', { sessionID, assistantMessageID, error: answer.error })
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
    await take(parentID, `${REPORT} kind="subagent" sessionID="${sessionID}">\n${ending}\n</background-result>`, { by: 'task' })
  }
}

/** Stops the turn of a session, and answers whether it had one. */
function interrupt(sessionID) {
  const turn = turns.get(sessionID)
  if (turn === undefined || turn.signal.aborted) return false
  if (sessionID === log.conversation) log.interrupts += 1
  log.stopped.push(sessionID)
  saveLog()
  turn.stop.abort()
  turn.release?.(null)
  return true
}

/** Works for `ms`, or until it is let go, and answers what it then says. */
async function lasting(turn, ms) {
  const timer = ms === undefined ? undefined : setTimeout(() => turn.release('Done.'), ms)
  const said = await new Promise((release) => (turn.release = release))
  clearTimeout(timer)
  turn.release = null
  if (turn.signal.aborted) throw new Stopped()
  return said
}

/** What one message has it do: answers what it said. */
async function perform(turn, line) {
  const trimmed = line.trim()
  const [command, arg] = trimmed.split(/\s+/, 2)
  const rest = trimmed.slice(command.length).trim()
  switch (command) {
    case '/busy':
      return lasting(turn, arg === 'hold' ? undefined : Number(arg) || 1000)
    case REPORT:
      return lasting(turn, REPORT_TURN_MS)
    case '/wait': {
      const isUntold = arg === 'unhooked'
      const ask = (target) =>
        useTool(turn, { entry: {}, tool: 'shell', input: { command: target }, wants: [['shell', [target]]], isUntold })
      const ran = await Promise.all([ask('make'), ...(arg === 'two' ? [ask('other-tool')] : [])])
      return ran.every(({ outcome }) => outcome === 'allowed') ? 'Allowed.' : 'Denied.'
    }
    case '/fail':
      throw new Failed(rest || 'the provider refused')
    case '/act':
      return act(turn, rest)
    case '/task':
      return task(turn, arg, rest.slice((arg ?? '').length).trim())
    case '/mcp':
      return mcp(turn, rest)
    case '/child':
      return child(turn, rest)
    default: {
      if (turn.sessionID === log.conversation) {
        log.prompts.push(line)
        saveLog()
      }
      const { providerID } = turn.answer.model
      const provider = config.providers[providerID]
      return provider === undefined ? `Noted: ${line}` : askProvider(turn, provider, line)
    }
  }
}

/** The text and the calls of one streamed answer. */
async function readAnswer(response) {
  const answered = { text: '', calls: [] }
  for (const line of (await response.text()).split('\n')) {
    if (!line.startsWith('data:') || line.includes('[DONE]')) continue
    const { error, choices } = JSON.parse(line.slice('data:'.length))
    if (error !== undefined) throw new Failed(String(error.message))
    const delta = choices?.[0]?.delta
    answered.text += delta?.content ?? ''
    for (const { index, id, function: called } of delta?.tool_calls ?? []) {
      answered.calls[index] ??= { id, name: called.name, arguments: '' }
      answered.calls[index].arguments += called.arguments ?? ''
    }
  }
  return answered
}

/** Puts `line` to the model of its provider, and what its calls answered, until it only says something. */
async function askProvider(turn, { settings, models }, line) {
  const { id, variant } = turn.answer.model
  const { body = {}, settings: set = {} } = models[id]?.variants?.find((one) => one.id === variant) ?? {}
  const messages = [
    { role: 'system', content: log.instructions },
    { role: 'user', content: line }
  ]
  for (;;) {
    const tools = Object.values(turn.tools).flat()
    const response = await fetch(`${settings.baseURL}/chat/completions`, {
      method: 'POST',
      signal: turn.signal,
      headers: { 'content-type': 'application/json', authorization: `Bearer ${settings.apiKey}` },
      body: JSON.stringify({
        ...body,
        ...(set.reasoningEffort === undefined ? {} : { reasoning_effort: set.reasoningEffort }),
        model: id,
        stream: true,
        messages,
        tools: tools.map((name) => ({ type: 'function', function: { name, parameters: { type: 'object' } } }))
      })
    })
    if (!response.ok) throw new Failed((await response.json()).error.message)
    const { text, calls } = await readAnswer(response)
    log.asked.push({ model: id, variant: variant ?? null, tools, said: text || calls.map(({ name }) => name).join() })
    saveLog()
    if (calls.length === 0) return text
    messages.push({
      role: 'assistant',
      content: null,
      tool_calls: calls.map((call) => ({ id: call.id, type: 'function', function: { name: call.name, arguments: call.arguments } }))
    })
    for (const call of calls) {
      const server = Object.keys(turn.tools).find((name) => turn.tools[name].includes(call.name))
      const said = server === undefined ? `Tool ${call.name} not found` : await mcp(turn, `${server} ${call.name.slice(server.length + 1)} ${call.arguments}`)
      messages.push({ role: 'tool', tool_call_id: call.id, content: said })
    }
  }
}

// ---------------------------------------------------------------------------
// Its tools
// ---------------------------------------------------------------------------

/**
 * One tool call: the plugins hear of it, each thing it wants is permitted, and
 * then `run` does it. Answers `{ outcome, text, isError }`. One inside the
 * call `script` is asked for as that.
 */
async function useTool(turn, { entry, tool, input, wants, server, script, isUntold, metadata, run = async () => 'Done.' }) {
  const call = { id: `call_${randomUUID()}`, entry, isUntold }
  const source = script === undefined ? call : { id: script, entry }
  entries.set(source.id, entry)
  const info = {
    name: server === undefined ? tool : tool.slice(server.length + 1),
    description: tool === 'shell' ? `Commands run on this computer using ${SHELL}. Quote paths.` : '',
    options: server === undefined ? {} : { namespace: server }
  }
  const event = { tool, info, codemode: script !== undefined, input, sessionID: turn.sessionID, agent: 'build', messageID: 'msg_fake', id: call.id }
  holdWhile(own('hold-tool'))
  // What a script calls is no part of the answer.
  const part = { type: 'tool', id: call.id, name: tool, time: { created: Date.now(), ran: Date.now() }, state: { status: 'running', input, metadata: {} } }
  const tell = (what, data) => {
    if (script === undefined) emit(`session.tool.${what}`, { sessionID: turn.sessionID, assistantMessageID: turn.answer.id, id: call.id, ...data })
  }
  if (script === undefined) turn.answer.content.push(part)
  tell('input.started', { name: tool })
  tell('called', { input })
  entry.outcome = null
  // The turn has the result only once the plugins have seen it.
  const settle = async (outcome, text, isError) => {
    const result = { content: [{ type: 'text', text }], ...(isError ? {} : { metadata: metadata?.() }) }
    await askHooks('execute.after', { ...event, ...(isError ? { status: 'error', error: { message: text } } : { status: 'completed', result }) })
    entry.outcome = outcome
    saveLog()
    const came = { ...result, ...(isError && { error: { type: 'unknown', message: text } }) }
    part.state = { status: isError ? 'error' : 'completed', input, ...came }
    part.time.completed = Date.now()
    tell(isError ? 'failed' : 'success', came)
    return { outcome, text, isError }
  }
  try {
    await askHooks('execute.before', event).catch((error) => {
      throw turn.signal.aborted ? new Stopped() : new Refused(String(error?.message ?? error))
    })
    for (const [action, resources, metadata] of wants) await permit(turn, source, action, resources, metadata)
    const text = await run(event.input, call.id)
    return await settle(entry.asked ? 'allowed' : 'ran', text, false)
  } catch (error) {
    if (error instanceof Stopped || turn.signal.aborted) {
      await settle('aborted', 'Interrupted', true)
      throw new Stopped()
    }
    const isRefused = error instanceof Refused
    const said = await settle(isRefused ? (entry.asked ? 'declined' : 'refused') : 'failed', String(error?.message ?? error), true)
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

/** What a tool says of a file it changed: the whole of it, before and after. */
function changed(file, before, after) {
  const linesOf = (text) => text.split('\n').slice(0, -1)
  const [removed, added] = [linesOf(before), linesOf(after)]
  const range = (lines) => `${lines.length === 0 ? '0' : '1'},${String(lines.length)}`
  const patch = [`--- ${file}`, `+++ ${file}`, `@@ -${range(removed)} +${range(added)} @@`, ...removed.map((line) => `-${line}`), ...added.map((line) => `+${line}`), '']
  return { file, patch: patch.join('\n'), additions: added.length, deletions: removed.length, status: before === '' ? 'added' : 'modified' }
}

/** The commands that go on in the background, by their names. */
const commands = new Map()

/** `/task command <name>` or `/task end <name>`. */
async function task(turn, what, name) {
  if (what === 'command') {
    const shellID = `sh_${randomUUID()}`
    commands.set(name, shellID)
    const metadata = () => ({ shellID, status: 'running', truncated: false })
    const run = async () => `Command moved to the background (shell ID: ${shellID}).`
    return (await useTool(turn, { entry: {}, tool: 'shell', input: { command: name, background: true }, wants: [], metadata, run })).text
  }
  const shellID = commands.get(name)
  if (what !== 'end' || shellID === undefined) return 'usage: /task command|end <name>'
  commands.delete(name)
  const said = `${REPORT} kind="shell" id="job_${shellID}" state="completed" command="${name}">\nIt is over.\n</background-result>`
  await take(turn.sessionID, said, { by: 'task', description: name, metadata: { source: 'shell', shellID, state: 'completed' } })
  return `Ended ${name}`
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
  const isEdit = kind === 'write' || kind === 'edit'
  const file = resolve(cwd, target)
  const before = isEdit && existsSync(file) ? readFileSync(file, 'utf8') : ''
  const { text } = await useTool(turn, {
    entry,
    tool,
    input,
    wants,
    metadata: () => (isEdit ? { files: [changed(file, before, readFileSync(file, 'utf8'))] } : {}),
    async run() {
      if (kind === 'write') writeFileSync(resolve(cwd, target), input.content)
      if (kind === 'edit') writeFileSync(resolve(cwd, target), `edited by ${BACKEND}\n`)
      return 'Done.'
    }
  })
  return text
}

/** The revision of the protocol that is asked about first, and the one before it. */
const NEW_MCP = '2026-07-28'
const OLD_MCP = '2025-11-25'
const CLIENT = { name: BACKEND, version: VERSION }

/** Sends `server` one JSON-RPC message of the revision it is spoken to in, unless `signal` cuts it off. */
function post(server, message, signal) {
  const { method, params } = message
  const isNew = server.revision === NEW_MCP
  const meta = {
    'io.modelcontextprotocol/protocolVersion': NEW_MCP,
    'io.modelcontextprotocol/clientCapabilities': {},
    'io.modelcontextprotocol/clientInfo': CLIENT
  }
  return fetch(server.url, {
    method: 'POST',
    signal: signal ?? null,
    headers: {
      'content-type': 'application/json',
      accept: 'application/json, text/event-stream',
      'mcp-protocol-version': server.revision,
      ...(isNew ? { 'mcp-method': method } : {}),
      ...(isNew && params?.name !== undefined ? { 'mcp-name': params.name } : {}),
      ...(server.session === undefined ? {} : { 'mcp-session-id': server.session }),
      ...server.headers
    },
    body: JSON.stringify({ jsonrpc: '2.0', ...message, ...(isNew ? { params: { ...params, _meta: meta } } : {}) })
  })
}

/** Puts one JSON-RPC request to `server`, and answers what it answered. */
async function askServer(server, method, params, signal) {
  const response = await post(server, { id: 1, method, params }, signal)
  server.session = response.headers.get('mcp-session-id') ?? server.session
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
 * where there is none, then the files its config names, each file once, then
 * the skills, one of each name.
 */
function loadInstructions() {
  const walked = foldersAbove().flatMap((dir) => [join(dir, 'AGENTS.md'), join(dir, 'CLAUDE.md')].filter((file) => existsSync(file)).slice(0, 1))
  const skills = new Map()
  const load = (path) => {
    const file = join(path, 'SKILL.md')
    if (existsSync(file)) {
      const field = (name) => new RegExp(`^${name}:\\s*(.*)$`, 'm').exec(readFileSync(file, 'utf8'))?.[1].trim()
      const name = field('name') ?? basename(path)
      skills.set(name, `- \`${name}\`: ${field('description') ?? ''} (${resolve(file)})`)
    } else if (existsSync(path)) {
      for (const entry of readdirSync(path)) if (existsSync(join(path, entry, 'SKILL.md'))) load(join(path, entry))
    }
  }
  for (const dir of foldersAbove()) for (const of of ['.claude', '.agents', '.opencode']) load(join(dir, of, 'skills'))
  for (const path of config.skills) load(resolve(path))
  const files = [...walked, ...config.instructions.filter((file) => existsSync(file))].map((file) => realpathSync.native(file))
  const texts = [...new Set(files)].map((file) => readFileSync(file, 'utf8'))
  log.instructions = [...texts, [...skills.values()].join('\n')].join('\n\n')
  saveLog()
}

/** Begins with `server` as its revision asks, and answers its tools. */
async function begin(server) {
  server.revision = NEW_MCP
  const known = await askServer(server, 'server/discover', {}).catch(() => undefined)
  if (!known?.supportedVersions?.includes(NEW_MCP)) {
    server.revision = OLD_MCP
    await askServer(server, 'initialize', { protocolVersion: OLD_MCP, capabilities: {}, clientInfo: CLIENT })
    await post(server, { method: 'notifications/initialized' })
  }
  return (await askServer(server, 'tools/list', {})).tools
}

/** Reads each server's tools. */
async function connect() {
  while (holds('hold-mcp')) await new Promise((later) => setTimeout(later, 20))
  await Promise.all(
    Object.entries(config.servers).map(async ([name, server]) => {
      try {
        const tools = await begin(server)
        log.mcpTools[name] = tools.map((tool) => `${name}_${tool.name}`)
        serverStates.set(name, 'connected')
      } catch (error) {
        serverStates.set(name, 'failed')
        notice(`MCP ${name}: ${String(error?.message ?? error)}`)
      }
    })
  )
  saveLog()
}

/** Opens the way a test asks a server by, with the launch's token, and logs it. */
async function openWay() {
  const way = http.createServer((request, response) => {
    const server = config.servers[decodeURIComponent(request.url.slice(1))]
    if (server === undefined) return response.writeHead(404).end()
    const headers = Object.fromEntries(Object.entries(request.headers).filter(([name]) => !['host', 'authorization'].includes(name)))
    const onward = http.request(server.url, { method: request.method, headers: { ...headers, ...server.headers } }, (answer) => {
      response.writeHead(answer.statusCode, answer.headers)
      answer.pipe(response)
    })
    onward.on('error', () => response.destroy())
    response.on('close', () => onward.destroy())
    request.pipe(onward)
  })
  await new Promise((listening) => way.listen(0, '127.0.0.1', listening))
  way.unref()
  for (const [name, server] of Object.entries(config.servers)) {
    const token = String(server.headers?.Authorization ?? '').replace(/^Bearer /, '')
    const url = `http://127.0.0.1:${String(way.address().port)}/${encodeURIComponent(name)}`
    // Which token it is, and not the token.
    log.mcpServers[name] = { url, bearer: `sha256-${createHash('sha256').update(token).digest('hex')}` }
  }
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
  if (!(turn.tools[name] ?? []).includes(toolName)) {
    Object.assign(entry, { outcome: 'unknown', isError: true, text: `No tool named ${toolName}` })
    saveLog()
    return entry.text
  }
  let isError = false
  const theirs = {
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
  }
  let used
  if (config.servers[name].codemode === false) used = await useTool(turn, theirs)
  else {
    const code = `return await tools[${JSON.stringify(name)}].${tool}(${JSON.stringify(input)})`
    const run = async (_, script) => (used = await useTool(turn, { ...theirs, script })).text
    await useTool(turn, { entry: {}, tool: 'execute', input: { code }, wants: [], run })
  }
  Object.assign(entry, { isError: used.isError || isError, text: used.text })
  saveLog()
  return used.text
}

/** `/child <line>`: a subagent, a session of its own that works in the background, has its parent's mark and works on the model its call names. */
async function child(turn, task) {
  const entry = { kind: 'child', target: task, answer: null, outcome: null, asked: false }
  log.actions.push(entry)
  let started
  const { text } = await useTool(turn, {
    entry,
    metadata: () => ({ sessionID: started, status: 'running' }),
    tool: 'subagent',
    input: { agent: 'general', description: 'a task', prompt: task, model: `${CLOUD_MODEL.providerID}/${CLOUD_MODEL.id}` },
    wants: [['subagent', ['general']]],
    async run(input) {
      const { metadata, model: own } = sessionOf(turn.sessionID)
      const model = modelNamed(input.model) ?? modelNamed(config.agents.general?.model) ?? own
      if (model?.variant !== undefined && !VARIANTS.includes(model.variant)) {
        throw new Failed(`Variant "${model.variant}" is not available for ${model.providerID}/${model.id}`)
      }
      const { id } = createSession({ parentID: turn.sessionID, agent: 'general', model, metadata })
      started = id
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

const PICTURES = { '.png': 'image/png', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.gif': 'image/gif', '.webp': 'image/webp' }
/** The pictures in the box, by what stands for each there. */
const pasted = new Map()

/** The path a paste of `text` names: without its quotes and, but on Windows, a shell's backslashes. */
function pastedPath(text) {
  const raw = text.trim().replace(/^['"]+|['"]+$/g, '')
  return process.platform === 'win32' ? raw : raw.replace(/\\(.)/g, '$1')
}

/** What a paste of `text` puts in the box: a picture's path something that stands for it. */
function boxed(text) {
  const path = pastedPath(text)
  const mime = PICTURES[extname(path).toLowerCase()]
  if (mime === undefined || !existsSync(path)) return text
  const tag = `[Image ${String(pasted.size + 1)}]`
  const data = readFileSync(path).toString('base64')
  pasted.set(tag, { name: basename(path), mime, data, source: { type: 'uri', uri: pathToFileURL(path).href } })
  return tag
}

/** The files `line` has something of the box for. */
function filesIn(line) {
  const files = [...pasted].flatMap(([text, file]) => {
    const start = line.indexOf(text)
    return start < 0 ? [] : [{ ...file, mention: { start, end: start + text.length, text } }]
  })
  pasted.clear()
  return files.length === 0 ? undefined : files
}

/** Sends `line` from the screen, in the session on it or the one it begins. */
async function send(line) {
  const files = filesIn(line)
  await pluginsReady
  const isFirst = route.type === 'home'
  try {
    if (isFirst) {
      const session = createSession({ id: log.conversation ?? undefined })
      route = { type: 'session', sessionID: session.id }
      log.conversation = session.id
    }
    switchModel(route.sessionID, screenModel(sessionOf(route.sessionID)))
    await take(route.sessionID, line, { by: 'screen', files })
    hasSent = true
  } catch (error) {
    if (isFirst) {
      route = { type: 'home' }
      log.conversation = null
    }
    box = line
    notice(`Failed to ${isFirst ? 'set up session' : 'send prompt'}: ${String(error?.message ?? error)}`)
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
    case '/compact':
      return void (route.type === 'session' ? compact(route.sessionID) : show('nothing to sum up'))
    case '/undo':
    case '/redo':
      return undo(command === '/redo')
    case '/models':
      hasSent = true
      switchModel(route.sessionID, modelNamed(arg))
      return show(`Model ${arg}`)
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
  if (key === '\r') return asked.settle(asked.reasoning ? 'reject' : asked.choice)
  // For a subagent's request, Escape opens a box for the reason.
  if (asked.sessionID === route.sessionID || asked.reasoning) return asked.settle('reject')
  asked.reasoning = true
  drawDialog()
}

function onSequence(sequence) {
  if (sequence === '\x1b[B' && dialogs.length > 0) dialogs[0].choice = 'always'
  if (sequence !== '\x1b') return
  if (dialogs.length > 0) answerDialog('escape')
  else if (stopKeys.includes('escape')) pressStop()
}

function onPaste(text, withSubmit) {
  log.pastes.push({ text, withSubmit })
  saveLog()
  if (dialogs.length > 0) return
  box += withSubmit ? `${text}\n` : boxed(text)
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
await openWay()
const connected = connect()
await loadPlugins()
if (!holds('hold-mcp')) await connected
if (isReopened) {
  const session = sessionOf(opts.session)
  noteModel(session)
  const said = ({ text, content = [] }) => text ?? content.flatMap((part) => part.text ?? []).join('\n')
  for (const message of session.messages) out(`${said(message)}\r\n`)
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
