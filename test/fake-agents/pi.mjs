// A stand-in for Pi (`pi`), shaped as 1.12.0 was measured: everything a test
// can observe of it, deterministically and with no network, so the host's
// tests never run the real one.
//
// - It refuses to start without FLOTI_PI_AGENT_DIR, the folder a test gives it
//   in place of `~/.pi/agent`, and with a PI_CODING_AGENT_DIR that names
//   another, so no test can reach the real one. Its run log is
//   `<folder>/fake-agent/<pid>.json`, in the shared shape (`common.mjs`).
// - `--version` prints `1.12.0` (a `fake-version` file in the folder, else
//   `FAKE_AGENT_VERSION`, changes it). `--help` lists the flags Floti passes.
// - `--list-models` prints its table of models, or what a `fake-models.txt`
//   file holds. With a `fake-signed-out` file it prints `No models
//   available`, exit 0. While a `fake-models-hang` file is there it never
//   answers, and starts a process that holds its output open; it writes its
//   own pid and that one's to `fake-models-hang.pids`. Each question put to it
//   is a line of `fake-asks.log`.
// - `auth login <provider>` asks for a code and signs it in, noted in
//   `fake-ready.json`. `llama.cpp` it refuses, and `auth check` does not know
//   it: that one is set up by `/login llama.cpp`, with the built-in extension
//   loaded, which asks for the server's address and a key.
// - `--print` with no message tells the extensions the session has started and
//   ends.
// - A flag Pi does not have is refused: `Error: Unknown option: <it>`, exit 1.
//
// It loads each `-e` extension as Pi does, the TypeScript as it is, and gives
// it Pi's API: `on`, `registerMcpServer`, `registerProvider`, `unregisterProvider`, `getCommands` and
// `getAllTools` (its search and its scripts, and not while the extensions load),
// and of its editor and its providers what `llama.ts` uses. So Floti's own
// extension runs here, and through it the real `floti hook pi`. Every run of
// that hook is logged in `hooks` as `{ event, answer, runs }`, read from the
// process the extension starts. A `hook-delay-ms` file makes each run take
// that much longer, after the hook has done its work.
//
// What it loads, as Pi orders it: each `--append-system-prompt` (a file's text
// or the text itself), one instruction file for its own folder and for each
// folder from the top of the drive down to the working one (the first there of
// CONTEXT_FILES), and the skills: `--skill`, its own folder's and, once the
// project is trusted, the project's.
//
// A prompt to a model of a provider an extension registered is put to that
// provider's address, with the tools its model is given. A call it answers with
// is carried out as any other, one of `codemode` as the call its input names:
// `{ tool, arguments }`. Each is logged in `asked` as `{ model, tools, said }`.
//
// A project with something of its own (`.pi`, or `.agents/skills` at or above
// it) has to be trusted: the extensions are asked, then the person.
//
// A tool of a registered MCP server is `mcp__<server>__<tool>`, every
// character but letters, digits and `_` turned into `_`. A tool with a
// parameter name providers reject is not declared: it is reachable from
// `codemode` alone, and the TUI says so. A `deferred` tool cannot be called
// until its search has found it, and never with `-builtin:tool-search` among
// the `extensions` in settings.json: no extension is told of such a call.
//
// Its session file is Pi's JSONL, version 3, and is there from the first
// message on. `--session-id` reopens the session of that id of this folder or
// begins one; `--session <path>` opens that file, in the session's own folder,
// and begins one there when it is missing, without a word. Its folder is one
// for all of them where PI_CODING_AGENT_SESSION_DIR or `sessionDir` in
// settings.json names it. A picture whose path is a line of a prompt it opens
// with `read`, whose result holds it.
//
// With PI_PROGRAM_STATUS=1 it reports itself with OSC 7501: `idle`, `working`,
// `blocked:kind=permission` with the dialog's title, `done`, and `clear` as it
// ends. Otherwise it only asks the terminal whether it takes them.
//
// Its input: bracketed paste, submitted by CR.
//   - Enter in a turn hands the text to that turn: it is taken before the turn
//     ends, which is still one turn.
//   - Escape aborts the turn, and puts what was handed to it and not taken
//     back into the editor, an empty line between each. The next text joins it.
//   - Ctrl+C clears the editor, and stops nothing. Twice in half a second
//     quits. Ctrl+D on an empty editor quits.
//   - Enter before the session has started sends nothing: the text stays.
//   - A dialog is Yes, highlighted, over No: Enter answers yes, Down and Enter
//     or Escape no. `y` and `n` answer it too, as at the other fakes.
//
// Commands typed at its prompt, as the other fakes have them:
//   /exit, /crash [code], /busy <ms>|hold, /idle [text], /flood <n>,
//   /shell <cmd>, /report <state> [text], /reload
//   /login llama.cpp  asks for the server's address, then a key; an address with
//                `missing` in it is a server that does not answer
//   /model <provider/id>  goes on with another model
//   /new         begins another conversation in the same process
//   /compact     puts a summary in place of what was said, or fails with nothing said
//   /tree        goes back to before the last prompt: what is said next is on
//                another way, and what was said since stays in the file
//   /wait [two]  a turn in which an extension asks the person, or asks twice at
//                once. Floti is not told what for.
//   /act <kind> <target>  one of its tools as its model would call it:
//                `read`, `write`, `edit` (of what `write` wrote), `run <command
//                line>` (bash) or `fetch <address>` (`web_fetch`, a tool some
//                extension has given it). Logged in `actions` as
//                `{ kind, target, answer, outcome, asked }`.
//   /mcp <server> <tool> [json]  a tool of a registered server, searched for first
//                where it is deferred; logged in `mcpCalls`.
//   anything else  a prompt: a turn, recorded and answered

import childProcess from 'node:child_process'
import { randomBytes, randomUUID } from 'node:crypto'
import { EventEmitter } from 'node:events'
import {
  appendFileSync,
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  realpathSync,
  statSync,
  writeFileSync
} from 'node:fs'
import { syncBuiltinESMExports } from 'node:module'
import { basename, dirname, join, resolve } from 'node:path'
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
  watchOwner
} from './common.mjs'

const BACKEND = 'pi'
const FOLDER_ENV = 'FLOTI_PI_AGENT_DIR'
const DEFAULT_VERSION = '1.12.0'
/** The one instruction file Pi reads of a folder: the first there. */
const CONTEXT_FILES = ['AGENTS.override.md', 'AGENTS.md', 'AGENTS.MD', 'CLAUDE.md', 'CLAUDE.MD']
const THINKING_LEVELS = ['off', 'minimal', 'low', 'medium', 'high', 'xhigh', 'max']
const SESSION_ID = /^[A-Za-z0-9](?:[A-Za-z0-9._-]*[A-Za-z0-9])?$/
/** The provider of an extension Pi has built in. */
const LLAMA_CPP = 'llama.cpp'
const BUILTIN_LLAMA = `builtin:${LLAMA_CPP}`
/** The parameter names every provider takes. */
const PARAMETER_NAME = /^[A-Za-z0-9_.-]+$/
const QUIT_WITHIN_MS = 500

const argv = process.argv.slice(2)
const out = (text) => process.stdout.write(text)
const fail = (message, code = 1) => {
  process.stderr.write(`${message}\n`)
  process.exit(code)
}

const OPTION_SPEC = (() => {
  const options = {}
  const add = (arity, ...flags) => {
    for (const [key, ...spellings] of flags) {
      for (const spelling of spellings) options[spelling] = { key, arity }
    }
  }
  add(
    'flag',
    ['version', '--version', '-v'],
    ['help', '--help', '-h'],
    ['offline', '--offline'],
    ['noSession', '--no-session'],
    ['noTools', '--no-tools', '-nt'],
    ['noBuiltinTools', '--no-builtin-tools', '-nbt'],
    ['noExtensions', '--no-extensions', '-ne'],
    ['noMcp', '--no-mcp'],
    ['noSkills', '--no-skills', '-ns'],
    ['noContextFiles', '--no-context-files', '-nc'],
    ['approve', '--approve', '-a'],
    ['noApprove', '--no-approve', '-na'],
    ['print', '--print', '-p'],
    ['verbose', '--verbose']
  )
  add(
    'value',
    ['agentDir', '--agent-dir'],
    ['provider', '--provider'],
    ['model', '--model'],
    ['models', '--models'],
    ['thinking', '--thinking'],
    ['name', '--name', '-n'],
    ['session', '--session'],
    ['sessionId', '--session-id'],
    ['sessionDir', '--session-dir'],
    ['systemPrompt', '--system-prompt'],
    ['tools', '--tools', '-t'],
    ['excludeTools', '--exclude-tools', '-xt']
  )
  add(
    'repeat',
    ['appendSystemPrompt', '--append-system-prompt'],
    ['skill', '--skill'],
    ['extension', '--extension', '-e']
  )
  add('optional', ['listModels', '--list-models'])
  return { options }
})()

/** Pi's own commands, whose arguments are not a session's. */
const isCommand = ['install', 'remove', 'update', 'list', 'auth'].includes(argv[0])

let parsed
try {
  parsed = isCommand ? { options: {}, positionals: [] } : parseArgv(argv, OPTION_SPEC)
} catch (err) {
  if (!(err instanceof UsageError)) throw err
  fail(`Error: ${err.message.replace(/^unknown option '(.*)'$/, 'Unknown option: $1')}`)
}
const opts = parsed.options

const agentDir = (process.env[FOLDER_ENV] ?? '').trim()
const own = (name) => join(agentDir, name)
const holds = (name) => agentDir !== '' && existsSync(own(name))

/** Notes a question Floti put to it, for a test that counts them. */
function noteAsked(words) {
  if (agentDir === '') return
  mkdirSync(agentDir, { recursive: true })
  appendFileSync(own('fake-asks.log'), `${words}\n`)
}

const VERSION = (holds('fake-version') ? readFileSync(own('fake-version'), 'utf8').trim() : '') || fakeVersion(DEFAULT_VERSION)

if (opts.version) {
  noteAsked('--version')
  out(`${VERSION}\n`)
  process.exit(0)
}
if (opts.help) {
  out(
    [
      'pi - AI coding assistant with read, bash, edit, write tools',
      '',
      'Usage:',
      '  pi [options] [--] [@files...] [messages...]',
      '',
      'Options:',
      '  --model <pattern>              Model pattern or ID',
      '  --thinking <level>             off, minimal, low, medium, high, xhigh, max',
      '  --session <path|id>            Use a session file or id',
      '  --session-id <id>              Use this session id, creating it if missing',
      '  --append-system-prompt <text>  Append text or a file to the system prompt',
      '  --skill <path>                 Load a skill file or directory',
      '  --extension, -e <path>         Load an extension file',
      '  --list-models [search]         List available models',
      '  --offline                      Disable startup network operations',
      ''
    ].join('\n')
  )
  process.exit(0)
}

if (agentDir === '') fail(`Error: the fake pi runs only with ${FOLDER_ENV} set, so it never reads ~/.pi`)
const asked = opts.agentDir ?? process.env.PI_CODING_AGENT_DIR
if (asked === undefined || resolve(asked) !== resolve(agentDir)) {
  fail(`Error: the fake pi was pointed at another folder than ${FOLDER_ENV}`)
}

// ---------------------------------------------------------------------------
// Its models
// ---------------------------------------------------------------------------

/** Provider, model, context, most output, thinking and images, as Pi lists them. */
const CATALOG = [
  ['ollama', 'demo-model:7b', '128K', '16.4K', 'no', 'no'],
  ['openai-codex', 'gpt-6-luna', '272K', '128K', 'yes', 'yes'],
  ['openai-codex', 'gpt-6.3-astra', '272K', '128K', 'yes', 'yes']
]

/** Listed once `auth login` or a test's `fake-ready.json` signs it in. */
const SIGNED_IN_LATER = [['anthropic', 'claude-demo', '200K', '64K', 'yes', 'yes']]

/** The providers signed in: a test's own list, or those of the catalog. */
function signedIn() {
  if (holds('fake-ready.json')) return JSON.parse(readFileSync(own('fake-ready.json'), 'utf8'))
  return holds('fake-signed-out') ? [] : [...new Set(CATALOG.map(([provider]) => provider))]
}

function signIn(provider) {
  writeFileSync(own('fake-ready.json'), JSON.stringify([...new Set([...signedIn(), provider])]))
  writeFileSync(own('auth.json'), '{}')
}

const changedSettings = () => (holds('settings.json') ? JSON.parse(readFileSync(own('settings.json'), 'utf8')) : {})

function changeSettings(change) {
  const settings = changedSettings()
  change(settings)
  writeFileSync(own('settings.json'), JSON.stringify(settings, null, 2))
}

const sourceOf = (entry) => (typeof entry === 'string' ? entry : entry.source)

/** Whether an entry is the package `named` is, whatever the version, as Pi tells. */
const isPackage = (named) => (entry) => {
  const name = (source) => source.replace(/^((?:npm:|git:)@?[^@]+)@.*$/, '$1')
  return name(sourceOf(entry)) === name(named)
}

/** Runs a command of Pi's own and answers its exit code. */
async function runCommand([command, ...rest]) {
  noteAsked(argv.join(' '))
  const named = rest[0]
  const packages = () => (holds('settings.json') ? (JSON.parse(readFileSync(own('settings.json'), 'utf8')).packages ?? []) : [])
  if (command === 'list') {
    const listed = packages().map((entry) => `  ${sourceOf(entry)}`)
    out(listed.length === 0 ? 'No packages installed.\n' : `User packages:\n${listed.join('\n')}\n`)
    return 0
  }
  if (command === 'install') {
    out(`Installing ${named}...\n`)
    if (named.includes('missing')) {
      process.stderr.write(`Error: ${named} was not found\n`)
      return 1
    }
    // One that is there already keeps its place and what else its entry says.
    changeSettings((settings) => {
      const had = settings.packages ?? []
      settings.packages = had.some(isPackage(named))
        ? had.map((entry) => (!isPackage(named)(entry) ? entry : typeof entry === 'string' ? named : { ...entry, source: named }))
        : [...had, named]
    })
    out(`Installed ${named}\n`)
    return 0
  }
  if (command === 'remove') {
    if (!packages().some(isPackage(named))) {
      process.stderr.write(`Error: No matching package found for ${named}\n`)
      return 1
    }
    changeSettings((settings) => (settings.packages = settings.packages.filter((entry) => !isPackage(named)(entry))))
    out(`Removed ${named}\n`)
    return 0
  }
  if (command === 'update') {
    out('Updated\n')
    return 0
  }
  if (named === 'check') {
    const provider = rest[rest.indexOf('--provider') + 1]
    if (!rest.includes('--no-refresh') || rest.includes('--credentials')) {
      fail('Error: Floti asks only with --no-refresh, and never for a credential')
    }
    if (provider === LLAMA_CPP) {
      out(`${JSON.stringify({ status: 'not_ready', provider, reason: 'provider_not_found' })}\n`)
      return 1
    }
    const isReady = signedIn().includes(provider)
    out(`${JSON.stringify({ status: isReady ? 'ready' : 'not_ready', provider })}\n`)
    return isReady ? 0 : 1
  }
  if (rest[1] === LLAMA_CPP) {
    process.stderr.write(`Unknown provider "${LLAMA_CPP}".\nProviders: anthropic, openai\n`)
    return 1
  }
  out(`Sign in to ${rest[1]}.\nPaste the code: `)
  const code = await new Promise((answer) => {
    let typed = ''
    process.stdin.on('data', (chunk) => {
      typed += chunk
      if (/[\r\n]/.test(typed)) answer(typed.trim())
    })
    process.stdin.on('end', () => answer(typed.trim()))
  })
  if (code === '') {
    process.stderr.write('Error: No code was given\n')
    return 1
  }
  signIn(rest[1])
  return 0
}

/** `rows` as `--list-models` prints them: columns two spaces apart, padded at the end too. */
function table(rows) {
  const all = [['provider', 'model', 'context', 'max-out', 'thinking', 'images'], ...rows]
  const widths = all[0].map((_, column) => Math.max(...all.map((row) => row[column].length)))
  return all.map((row) => row.map((cell, column) => cell.padEnd(widths[column])).join('  ')).join('\n')
}

if (isCommand) process.exit(await runCommand(argv))

if (opts.listModels !== undefined) {
  noteAsked('--list-models')
  if (holds('fake-models-hang')) {
    const held = childProcess.spawn(process.execPath, ['-e', 'setInterval(() => {}, 60000)'], {
      stdio: ['ignore', 'inherit', 'inherit'],
      windowsHide: true
    })
    writeFileSync(own('fake-models-hang.pids'), `${process.pid}\n${held.pid}\n`)
    // Never answers: nothing after this runs.
    await new Promise(() => setInterval(() => {}, 60000))
  }
  const listed = holds('fake-ready.json')
    ? [...CATALOG, ...SIGNED_IN_LATER].filter(([provider]) => signedIn().includes(provider))
    : CATALOG
  if (listed.length === 0 || (holds('fake-signed-out') && !holds('fake-ready.json'))) {
    out('No models available. Use /login to log into a provider via OAuth or API key.\n')
  } else {
    out(`${holds('fake-models.txt') ? readFileSync(own('fake-models.txt'), 'utf8').trimEnd() : table(listed)}\n`)
  }
  process.exit(0)
}

// ---------------------------------------------------------------------------
// Its session
// ---------------------------------------------------------------------------

if (opts.sessionId !== undefined && opts.session !== undefined) {
  fail('Error: --session-id cannot be combined with --session')
}
if (opts.sessionId !== undefined && !SESSION_ID.test(opts.sessionId)) {
  fail(`Error: Invalid session id '${opts.sessionId}'`)
}

/** A file's entries, one JSON object a line, or none where there is no file. */
function entriesOf(file) {
  try {
    return readFileSync(file, 'utf8')
      .split('\n')
      .filter((line) => line.trim() !== '')
      .map((line) => JSON.parse(line))
  } catch {
    return []
  }
}

const listDir = (folder) => {
  try {
    return readdirSync(folder, { withFileTypes: true })
  } catch {
    return []
  }
}

/** Where the sessions of `folder` are: one folder for all, where Pi was given it. */
function sessionsFolder(folder) {
  const set = (file) => {
    try {
      return JSON.parse(readFileSync(file, 'utf8')).sessionDir
    } catch {
      return undefined
    }
  }
  const given =
    opts.sessionDir ??
    process.env.PI_CODING_AGENT_SESSION_DIR ??
    set(join(folder, '.pi', 'settings.json')) ??
    set(own('settings.json'))
  if (given) return resolve(given)
  return own(join('sessions', `--${resolve(folder).replace(/^[/\\]/, '').replace(/[/\\:]/g, '-')}--`))
}

const started = new Date().toISOString()
const newSession = (id, file) => ({ id, cwd: process.cwd(), entries: [], file })

function openSession() {
  if (opts.session !== undefined) {
    const file = resolve(opts.session)
    const [header, ...entries] = entriesOf(file)
    if (header === undefined) return newSession(randomUUID(), file)
    return { id: header.id, cwd: header.cwd, entries, file }
  }
  const id = opts.sessionId ?? randomUUID()
  const folder = sessionsFolder(process.cwd())
  for (const entry of listDir(folder)) {
    if (!entry.name.endsWith(`_${id}.jsonl`)) continue
    const file = join(folder, entry.name)
    const [header, ...entries] = entriesOf(file)
    if (header?.id === id && resolve(header.cwd) === process.cwd()) return { id, cwd: header.cwd, entries, file }
  }
  if (opts.sessionId !== undefined) {
    process.stderr.write(
      `Warning: No project session found with id '${id}'; creating a new session with that id.\n`
    )
  }
  return newSession(id, join(folder, `${started.replace(/[:.]/g, '-')}_${id}.jsonl`))
}

let session = openSession()
const resumed = session.entries.length > 0
process.chdir(session.cwd)
const cwd = process.cwd()

let leaf = session.entries.at(-1)?.id ?? null

/** The model it is on: the one named, else the one the session was on last. */
const model = (() => {
  const last = session.entries
    .map(({ type, provider, modelId, message }) =>
      type === 'model_change' ? [provider, modelId] : message?.role === 'assistant' ? [message.provider, message.model] : null
    )
    .findLast((named) => named !== null)
  const [provider, ...id] = (opts.model ?? last?.join('/') ?? 'openai-codex/gpt-6-luna').split('/')
  return { provider, id: id.join('/') }
})()
/** What waits for the first message to be written with. */
const held = []

/** Adds an entry, the file being made with the first message. */
function record(type, fields) {
  const entry = { type, id: randomBytes(4).toString('hex'), parentId: leaf, timestamp: new Date().toISOString(), ...fields }
  leaf = entry.id
  held.push(entry)
  if (type !== 'message' && !existsSync(session.file)) return
  mkdirSync(dirname(session.file), { recursive: true })
  if (!existsSync(session.file)) {
    held.unshift({ type: 'session', version: 3, id: session.id, timestamp: started, cwd })
  }
  appendFileSync(session.file, held.splice(0).map((line) => `${JSON.stringify(line)}\n`).join(''))
}

const recordUser = (text) =>
  record('message', { message: { role: 'user', content: [{ type: 'text', text }], timestamp: Date.now() } })

/** A model's answer: `content`, and why it stopped. */
function recordAnswer(content, stopReason) {
  record('message', {
    message: {
      role: 'assistant',
      content,
      api: 'fake',
      provider: model.provider,
      model: model.id,
      usage: { input: 1000, output: 10, cacheRead: 0, cacheWrite: 0, totalTokens: 1010 },
      stopReason,
      timestamp: Date.now()
    }
  })
}

const recordText = (text, stopReason = 'stop') => recordAnswer([{ type: 'text', text }], stopReason)

const recordResult = (id, toolName, text, isError, { details, images = [] } = {}) =>
  record('message', {
    message: {
      role: 'toolResult',
      toolCallId: id,
      toolName,
      content: [{ type: 'text', text }, ...images],
      ...(details && { details }),
      isError,
      timestamp: Date.now()
    }
  })

const PICTURES = { png: 'image/png', jpg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp' }

/**
 * Opens each picture whose path is a line of `text`, as its model would: with
 * `read`, which the extensions are asked about as any other call.
 */
async function readPictures(text) {
  for (const path of text.split('\n').map((line) => line.trim())) {
    const mimeType = PICTURES[path.split('.').at(-1)]
    if (mimeType === undefined || !existsSync(path)) continue
    const id = `call_${randomUUID()}`
    const input = { path }
    recordAnswer([{ type: 'toolCall', id, name: 'read', arguments: input }], 'toolUse')
    const blocked = (await emit('tool_call', { toolCallId: id, toolName: 'read', input })).find((said) => said?.block === true)
    if (blocked !== undefined) {
      recordResult(id, 'read', blocked.reason, true)
      continue
    }
    const data = readFileSync(path).toString('base64')
    recordResult(id, 'read', `Read image file [${mimeType}]`, false, { images: [{ type: 'image', data, mimeType }] })
  }
}

// ---------------------------------------------------------------------------
// The run log
// ---------------------------------------------------------------------------

const PI_OWN = /^(PI_|AI_AGENT$|OSC7577_TOKEN$)/i
const runLog = new RunLog(agentDir, {
  backend: BACKEND,
  argv,
  conversation: session.id,
  sessionFile: session.file,
  resumed,
  model: opts.model ?? null,
  effort: opts.thinking ?? null,
  instructions: '',
  skills: {},
  extensions: opts.extension ?? [],
  // What it was given of its own variables, before it sets any itself.
  given: Object.fromEntries(Object.entries(process.env).filter(([name]) => PI_OWN.test(name))),
  trustAsked: false,
  trusted: null,
  launchDir: (process.env.FLOTI_LAUNCH_DIR ?? '').trim() || null,
  reports: process.env.PI_PROGRAM_STATUS === '1',
  hooks: [],
  actions: [],
  mcpCalls: [],
  mcpExposure: {},
  providers: {},
  asked: [],
  mcpTools: {},
  codemodeOnly: [],
  notices: []
})
const log = runLog.data
const saveLog = () => runLog.save()
saveLog()

process.env.AI_AGENT = 'pi'
process.env.PI_CODING_AGENT = 'true'

// ---------------------------------------------------------------------------
// The screen and its status
// ---------------------------------------------------------------------------

let buffer = ''
const b64 = (text) => Buffer.from(text, 'utf8').toString('base64')

/** Writes an OSC 7501 report of its own, where it was told the terminal takes them. */
function report(fields, message = null) {
  if (!log.reports) return
  const all = [...fields, ...(fields[0] === 'clear' ? [] : ['app=pi'])]
  if (message !== null) all.push(`msg=${b64(message)}`)
  out(`\x1b]7501;${all.join(':')}\x07`)
}

const drawPrompt = () => out(`\r\x1b[2K> ${buffer.replaceAll('\n', '\r\n  ')}`)

function answer(text) {
  out(`\r\n${text}\r\n\r\n`)
  drawPrompt()
}

let exiting = false
/** Ends it: the extensions hear of it first, but where it crashes. */
async function exit(code, { crash = false } = {}) {
  if (exiting) return
  exiting = true
  if (!crash) {
    await emit('session_shutdown', { reason: 'quit' })
    report(['clear'])
  }
  log.exitCode = code
  saveLog()
  process.exit(code)
}

// ---------------------------------------------------------------------------
// The hook, as an extension starts it
// ---------------------------------------------------------------------------

/** The call whose hook is running, which its answer is noted on. */
let calling = null
/** The runs that have not ended. */
const hookRuns = new Set()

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

/** The child of one run of the hook, seen from between it and the extension. */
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
    hookRuns.add(this)
  }

  ended(input, printed, code, error) {
    hookRuns.delete(this)
    let event = null
    try {
      event = JSON.parse(input).event
    } catch {
      // It never got its input.
    }
    const said = answerIn(printed)
    log.hooks.push({ event, answer: said, runs: [{ code, stderr: '', error }] })
    if (event === 'tool_call' && calling !== null) calling.answer = said
    saveLog()
    this.emit('logged')
  }
}

const realSpawn = childProcess.spawn
childProcess.spawn = (program, args, options) => {
  const child = realSpawn(program, args, options)
  return Array.isArray(args) && args[0] === 'hook' ? new HookChild(child) : child
}
syncBuiltinESMExports()

/** Waits for every run of the hook there is. */
async function hooksEnded() {
  // An extension starts the next as the one before it ends.
  await new Promise(setImmediate)
  while (hookRuns.size > 0) {
    await new Promise((done) => [...hookRuns][0].once('logged', done))
    await new Promise(setImmediate)
  }
}

// ---------------------------------------------------------------------------
// Its extensions
// ---------------------------------------------------------------------------

let handlers = []
let servers = {}
/** The tools each server listed. */
const toolsOf = {}
let providers = {}
/** The deferred tools its search has found. */
let found = new Set()
/** Whether its extensions are loading, when they may not ask for its tools. */
let loading = false
/** Whether nothing was answered since a compaction: how full it is is not known. */
let compacted = false
let aborting = new AbortController()

const ctx = {
  cwd,
  hasUI: !opts.print,
  get signal() {
    return aborting.signal
  },
  get model() {
    return { ...model }
  },
  sessionManager: { getSessionId: () => session.id, getSessionFile: () => session.file },
  getContextUsage: () => ({ tokens: compacted ? null : 1000 * log.prompts.length, contextWindow: 272000, percent: null }),
  modelRegistry: {
    getProviderAuthStatus: (provider) => ({ configured: signedIn().includes(provider) }),
    refresh: async () => ({ aborted: false, errors: new Map() })
  },
  shutdown: () => void exit(0),
  ui: {
    confirm,
    // Pi gives an editor what its own does on Enter. None is ever drawn here.
    setEditorComponent(factory) {
      if (factory !== undefined) factory().onSubmit = (line) => run(line)
    },
    setEditorText(text) {
      buffer = text
      drawPrompt()
    },
    notify(message) {
      log.notices.push(message)
      saveLog()
      answer(message)
    }
  }
}

const commands = () => [
  { name: 'mcp', description: 'Manage MCP servers', source: 'extension' },
  ...[...(log.trusted ? [join(cwd, '.pi', 'prompts')] : []), own('prompts')].flatMap((folder) =>
    listDir(folder)
      .filter(({ name }) => name.endsWith('.md'))
      .map(({ name }) => ({ name: name.slice(0, -3), description: 'A template', source: 'prompt' }))
  ),
  ...Object.keys(log.skills).map((name) => ({ name: `skill:${name}`, description: name, source: 'skill' }))
]

/** Tells every extension of `event`, and answers what each said that said something. */
async function emit(event, fields = {}) {
  const said = []
  for (const [on, handler] of handlers) {
    if (on !== event) continue
    const result = await handler({ type: event, ...fields }, ctx)
    if (result !== undefined) said.push(result)
  }
  return said
}

/** Whether its own search is on. */
const searches = () => !(changedSettings().extensions ?? []).includes('-builtin:tool-search')

let loads = 0
async function loadExtensions() {
  handlers = []
  servers = {}
  providers = {}
  found = new Set()
  loading = true
  loads += 1
  for (const file of opts.extension ?? []) {
    if (file === BUILTIN_LLAMA) continue
    const path = resolve(file)
    if (!existsSync(path)) fail(`Error: Failed to load extension "${path}": it does not exist`)
    const loaded = await import(`${pathToFileURL(path).href}?load=${String(loads)}`)
    await loaded.default({
      on: (event, handler) => void handlers.push([event, handler]),
      registerMcpServer(name, config) {
        if (servers[name] !== undefined && servers[name].by !== path) {
          throw new Error(`MCP server "${name}" is registered already`)
        }
        // Pi reads the variables a header names, and refuses one that is not set.
        const header = String(config.headers?.Authorization ?? '').replace(/\$\{(\w+)\}/g, (_, variable) => {
          const value = process.env[variable]
          if (value === undefined) throw new Error(`${variable} is not set`)
          return value
        })
        servers[name] = {
          by: path,
          url: config.url,
          bearer: header.replace(/^Bearer /, ''),
          exposure: config.exposure,
          toolExposure: config.toolExposure ?? {}
        }
        log.mcpExposure[name] = config.exposure
        saveLog()
      },
      registerProvider(name, config) {
        for (const field of ['baseUrl', 'apiKey', 'api', 'models']) {
          if (!config[field]) throw new Error(`Provider ${name}: "${field}" is required`)
        }
        providers[name] = config
        log.providers[name] = config.models
        saveLog()
      },
      unregisterProvider(name) {
        delete providers[name]
        delete log.providers[name]
        saveLog()
      },
      getCommands: commands,
      getAllTools() {
        if (loading) throw new Error('Action methods cannot be called during extension loading')
        const scripts = { name: 'codemode', reachesTools: () => [] }
        return searches() ? [{ name: 'tool_search', reachesTools: () => 'all' }, scripts] : [scripts]
      }
    })
  }
  loading = false
  log.mcpServers = Object.fromEntries(Object.entries(servers).map(([name, { url, bearer }]) => [name, { url, bearer }]))
  saveLog()
}

// ---------------------------------------------------------------------------
// Its dialogs
// ---------------------------------------------------------------------------

/** The dialog that is open: `pressed(key)` answers whether it took the key. */
let dialog = null

/** Opens a dialog, Yes over No, over the one that is open, and answers what was chosen. */
function choose(title, message) {
  out(`\r\n${title}\r\n${message.replaceAll('\n', '\r\n')}\r\n > Yes\r\n   No`)
  return new Promise((chosen) => {
    let yes = true
    const under = dialog
    dialog = (key) => {
      if (key === 'down' || key === 'up') yes = key === 'up'
      else if (['\r', 'y', 'n', 'escape'].includes(key)) {
        dialog = under
        log.answers.push(key)
        saveLog()
        out('\r\n')
        chosen(key === 'y' || (key === '\r' && yes))
      }
    }
  })
}

/** Asks for a line of text, and answers it, or `null` on Escape. */
function askLine(title) {
  out(`\r\n${title}\r\n> `)
  return new Promise((answered) => {
    let typed = ''
    const under = dialog
    dialog = (key) => {
      if (key === '\r' || key === 'escape') {
        dialog = under
        out('\r\n')
        answered(key === '\r' ? typed : null)
      } else if (key >= ' ' && key.length === 1) {
        typed += key
        out(key)
      }
    }
  })
}

/** How many dialogs are open. */
let dialogs = 0

/** `ctx.ui.confirm`. The extensions and the terminal are told of the first that opens and the last that closes. */
async function confirm(title, message, { signal } = {}) {
  if (signal?.aborted) return false
  dialogs += 1
  if (dialogs === 1) await emit('ui_prompt_start', { kind: 'confirm' })
  if (calling !== null) {
    calling.asked = true
    saveLog()
  }
  const chosen = choose(title, message)
  report(['state=blocked', 'kind=permission'], title)
  const yes = await chosen
  dialogs -= 1
  if (dialogs > 0) return yes
  if (inTurn) report(['state=working'])
  await emit('ui_prompt_end', { kind: 'confirm' })
  return yes
}

// ---------------------------------------------------------------------------
// What it loads
// ---------------------------------------------------------------------------

/** The folders from the top of the drive down to the working folder. */
function foldersAbove() {
  const folders = []
  for (let dir = cwd; ; dir = dirname(dir)) {
    folders.unshift(dir)
    if (dirname(dir) === dir) return folders
  }
}

const isDir = (path) => {
  try {
    return statSync(path).isDirectory()
  } catch {
    return false
  }
}

/** The project's own things, for which it has to be trusted. */
const needsTrust = () =>
  ['settings.json', 'extensions', 'skills', 'prompts', 'themes', 'mcp.json', 'SYSTEM.md', 'APPEND_SYSTEM.md'].some((name) =>
    existsSync(join(cwd, '.pi', name))
  ) || foldersAbove().some((folder) => existsSync(join(folder, '.agents', 'skills')))

async function decideTrust() {
  if (!needsTrust() || opts.approve) return true
  if (opts.noApprove) return false
  const said = (await emit('project_trust', { cwd })).find(({ trusted }) => trusted !== 'undecided')
  if (said !== undefined) return said.trusted === 'yes'
  log.trustAsked = true
  saveLog()
  return choose('Trust this project?', cwd)
}

/** Loads the skills in `path`, a skill's folder or one of such folders. */
function loadSkills(path, seen, lines) {
  if (!isDir(path)) return
  const file = join(path, 'SKILL.md')
  if (!existsSync(file)) {
    for (const entry of listDir(path)) {
      if (!entry.name.startsWith('.') && entry.name !== 'node_modules') loadSkills(join(path, entry.name), seen, lines)
    }
    return
  }
  const fields = {}
  for (const line of (/^---\r?\n([\s\S]*?)\r?\n---/.exec(readFileSync(file, 'utf8'))?.[1] ?? '').split(/\r?\n/)) {
    const pair = /^([A-Za-z_-]+):\s*(.*)$/.exec(line)
    if (pair !== null) fields[pair[1]] = pair[2].trim()
  }
  const real = realpathSync.native(file)
  const name = fields.name ?? basename(path)
  if (seen.has(real) || !fields.description) return
  seen.add(real)
  if (name in log.skills) return
  log.skills[name] = file
  lines.push(
    `  <skill>\n    <name>${name}</name>\n    <description>${fields.description}</description>\n    <location>${file}</location>\n  </skill>`
  )
}

function loadAll() {
  const parts = []
  const appended = (opts.appendSystemPrompt ?? []).map((given) =>
    existsSync(given) ? readFileSync(given, 'utf8') : given
  )
  if (appended.length === 0) {
    const file = [...(log.trusted ? [join(cwd, '.pi', 'APPEND_SYSTEM.md')] : []), own('APPEND_SYSTEM.md')].find((path) =>
      existsSync(path)
    )
    if (file !== undefined) appended.push(readFileSync(file, 'utf8'))
  }
  if (appended.length > 0) {
    log.composedInstructions = appended.join('\n\n')
    parts.push(`<addendum>\n${log.composedInstructions}\n</addendum>`)
  }

  const context = []
  for (const folder of opts.noContextFiles ? [] : [agentDir, ...foldersAbove()]) {
    const name = CONTEXT_FILES.find((candidate) => existsSync(join(folder, candidate)))
    if (name === undefined) continue
    const file = join(folder, name)
    log.instructionFiles.push(file)
    context.push(`<project_instructions path="${file}">\n${readFileSync(file, 'utf8')}\n</project_instructions>`)
  }
  if (context.length > 0) parts.push(`<project_context>\n${context.join('\n\n')}\n</project_context>`)

  const seen = new Set()
  const lines = []
  if (!opts.noSkills) {
    if (log.trusted) {
      loadSkills(join(cwd, '.pi', 'skills'), seen, lines)
      for (const folder of foldersAbove().reverse()) {
        loadSkills(join(folder, '.agents', 'skills'), seen, lines)
        if (existsSync(join(folder, '.git'))) break
      }
    }
    loadSkills(own('skills'), seen, lines)
  }
  for (const path of opts.skill ?? []) {
    if (!existsSync(path)) log.notices.push(`skill path does not exist: ${path}`)
    loadSkills(resolve(path), seen, lines)
  }
  if (lines.length > 0) parts.push(`<skills>\n<available_skills>\n${lines.join('\n')}\n</available_skills>\n</skills>`)
  log.instructions = parts.join('\n\n')
  saveLog()
}

// ---------------------------------------------------------------------------
// Turns
// ---------------------------------------------------------------------------

/** Whether a turn runs, from its first message to where it settles. */
let inTurn = false
/** What `/busy` holds open: `{ held, timer }`. */
let busy = null
/** Whether the turn is on a tool call, which Escape cuts off. */
let usingTool = false
/** What was entered in a turn, for the turn to take. */
const steering = []

async function turnBegan(line) {
  recordUser(line)
  if (inTurn) return
  inTurn = true
  aborting = new AbortController()
  report(['state=working'])
  await emit('agent_start')
}

/** The answer to what the turn was on; it settles unless it was handed more. */
async function turnEnded() {
  await emit('turn_end')
  const next = steering.shift()
  if (next !== undefined) {
    log.joined.push(next)
    return run(next)
  }
  await emit('agent_settled', { aborted: false })
  // Told before the terminal is, so that nothing is typed while the hook runs.
  await hooksEnded()
  inTurn = false
  report(['state=done'], 'Done.')
  holdReading(own('hold-reading'))
  // What was entered while the turn settled begins the next one.
  const late = steering.shift()
  if (late !== undefined) return run(late)
}

/** Escape in a turn. */
async function abort() {
  log.interrupts += 1
  saveLog()
  if (busy?.timer) clearTimeout(busy.timer)
  busy = null
  usingTool = false
  aborting.abort()
  recordText('Working on', 'aborted')
  inTurn = false
  buffer = [...steering.splice(0), buffer].filter((text) => text !== '').join('\n\n')
  report(['state=idle'])
  answer('Operation aborted')
  holdReading(own('hold-reading'))
  await emit('agent_settled', { aborted: true })
}

function submit(line, key) {
  log.received.push(line)
  log.submitKeys.push(key)
  if (inTurn && !(busy !== null && /^\/idle\b/.test(line.trim()))) {
    steering.push(line)
    log.queued.push(line)
    saveLog()
    out(`\r\nSteering: ${line.replaceAll('\n', '\r\n')}\r\n`)
    return
  }
  saveLog()
  void run(line)
}

// ---------------------------------------------------------------------------
// Its tools
// ---------------------------------------------------------------------------

/**
 * One tool call as a turn: the extensions are asked first, and each may stop
 * it. `perform` carries it out, and `settled(result)` hears what came of it.
 */
async function useTool({ line, toolName, input, entry, perform, settled, declared = async () => true }) {
  usingTool = true
  const began = turnBegan(line)
  holdWhile(own('hold-tool'))
  const { signal } = aborting
  const stopped = () => {
    entry.outcome = 'aborted'
    saveLog()
  }
  await began
  if (signal.aborted) return stopped()
  const known = await declared()
  if (signal.aborted) return stopped()
  const id = `call_${randomUUID()}`
  recordAnswer([{ type: 'toolCall', id, name: toolName, arguments: input }], 'toolUse')
  calling = entry
  const blocked = known
    ? (await emit('tool_call', { toolCallId: id, toolName, input })).find((said) => said?.block === true)
    : undefined
  calling = null
  if (signal.aborted) return stopped()
  let result
  if (!known) {
    entry.outcome = 'unknown'
    result = { text: `Tool ${toolName} not found`, isError: true }
  } else if (blocked !== undefined) {
    entry.outcome = entry.asked ? 'declined' : 'refused'
    result = { text: blocked.reason, isError: true }
  } else {
    result = await Promise.resolve()
      .then(perform)
      .catch((error) => ({ text: String(error?.message ?? error), isError: true }))
    if (signal.aborted) return stopped()
    entry.outcome = entry.asked ? 'allowed' : 'ran'
  }
  usingTool = false
  settled(result)
  saveLog()
  recordResult(id, toolName, result.text, result.isError, { details: result.details })
  recordText(result.text)
  answer(result.text)
  await turnEnded()
}

/** `/act <kind> <target>`: one of its own tools. */
function act(line, rest) {
  const [, kind = '', target = ''] = /^(\S+)\s*([\s\S]*)$/.exec(rest) ?? []
  const tools = {
    read: ['read', { path: target }],
    write: ['write', { path: target, content: `written by ${BACKEND}\n` }],
    edit: ['edit', { path: target, edits: [{ oldText: `written by ${BACKEND}`, newText: `edited by ${BACKEND}` }] }],
    run: ['bash', { command: target }],
    fetch: ['web_fetch', { url: target }]
  }
  const tool = tools[kind]
  if (tool === undefined || target === '') return answer('usage: /act read|write|edit|run|fetch <target>')
  const [toolName, input] = tool
  const entry = { kind, target, answer: null, outcome: null, asked: false }
  log.actions.push(entry)
  saveLog()
  return useTool({
    line,
    toolName,
    input,
    entry,
    perform() {
      if (kind === 'write') writeFileSync(resolve(cwd, target), input.content)
      if (kind !== 'edit') return { text: 'Done.', isError: false }
      writeFileSync(resolve(cwd, target), `edited by ${BACKEND}\n`)
      const change = `-written by ${BACKEND}\n+edited by ${BACKEND}\n`
      const patch = `--- ${target}\n+++ ${target}\n@@ -1,1 +1,1 @@\n${change}`
      return { text: 'Done.', isError: false, details: { diff: change, patch, firstChangedLine: 1 } }
    },
    settled() {}
  })
}

/** Puts one JSON-RPC request to `server`, and answers what it answered, unless `signal` cuts it off. */
async function askServer(server, method, params, signal) {
  const response = await fetch(server.url, {
    method: 'POST',
    signal: signal ?? null,
    headers: {
      'content-type': 'application/json',
      accept: 'application/json, text/event-stream',
      authorization: `Bearer ${server.bearer}`
    },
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

const toolNameOf = (server, tool) => `mcp__${server}__${tool}`.replace(/[^A-Za-z0-9_]/g, '_')

/** Whether every parameter in `schema` has a name providers take. */
function isDeclarable(schema) {
  if (Array.isArray(schema)) return schema.every(isDeclarable)
  if (typeof schema !== 'object' || schema === null) return true
  return Object.entries(schema).every(([key, value]) => {
    if (key === 'properties' && typeof value === 'object' && value !== null && !Array.isArray(value)) {
      return Object.entries(value).every(([name, property]) => PARAMETER_NAME.test(name) && isDeclarable(property))
    }
    return ['const', 'enum', 'default', 'examples'].includes(key) || isDeclarable(value)
  })
}

/** Reads each server's tools, and says which its model is not given. */
async function listTools() {
  const problems = []
  await Promise.all(
    Object.entries(servers).map(async ([name, server]) => {
      let tools
      try {
        tools = (await askServer(server, 'tools/list', {})).tools
      } catch (error) {
        problems.push(`${name}: failed: ${String(error?.message ?? error)}`)
        return
      }
      toolsOf[name] = tools
      const direct = (tool) => (server.toolExposure[tool.name] ?? server.exposure) === 'direct'
      const demoted = tools.filter((tool) => direct(tool) && !isDeclarable(tool.inputSchema))
      log.mcpTools[name] = tools.filter((tool) => !demoted.includes(tool)).map((tool) => toolNameOf(name, tool.name))
      if (demoted.length === 0) return
      log.codemodeOnly.push(...demoted.map((tool) => toolNameOf(name, tool.name)))
      const names = demoted.map((tool) => tool.name).join(', ')
      problems.push(`${name}: ${names} only reachable from codemode (parameter names providers reject)`)
    })
  )
  if (problems.length > 0) {
    ctx.ui.notify(`MCP servers need attention:\n${problems.map((line) => `  ${line}`).join('\n')}\nRun /mcp to fix.`)
  }
  saveLog()
}

/** Whether `tool` of the server `name` is declared to the model, which searches for it first where it is deferred. */
async function declares(name, tool) {
  const server = servers[name]
  const toolName = toolNameOf(name, tool)
  if (server === undefined || (server.toolExposure[tool] ?? server.exposure) !== 'deferred' || found.has(toolName)) return true
  if (!searches()) return false
  const call = { toolCallId: `call_${randomUUID()}`, toolName: 'tool_search', input: { query: tool } }
  recordAnswer([{ type: 'toolCall', id: call.toolCallId, name: call.toolName, arguments: call.input }], 'toolUse')
  const blocked = (await emit('tool_call', call)).find((said) => said?.block === true)
  recordResult(call.toolCallId, call.toolName, blocked?.reason ?? `Loaded 1 tool: ${toolName}`, blocked !== undefined)
  if (blocked === undefined) found.add(toolName)
  return blocked === undefined
}

/** `/mcp <server> <tool> [json]`: a tool of a server an extension registered. */
function mcp(line, rest) {
  const words = /^(\S+)\s+(\S+)\s*([\s\S]*)$/.exec(rest)
  if (words === null) return answer('usage: /mcp <server> <tool> [json]')
  const [, name, tool, given] = words
  let input = {}
  try {
    if (given.trim() !== '') input = JSON.parse(given)
  } catch {
    return answer(`mcp: the arguments are not JSON: ${given}`)
  }
  const entry = { server: name, tool, arguments: input, answer: null, outcome: null, asked: false, isError: null, text: null }
  log.mcpCalls.push(entry)
  saveLog()
  const toolName = toolNameOf(name, tool)
  return useTool({
    line,
    toolName,
    input,
    entry,
    declared: () => declares(name, tool),
    async perform() {
      if (servers[name] === undefined) return { text: `Tool ${toolName} not found`, isError: true }
      if (log.codemodeOnly.includes(toolName)) {
        return { text: `Tool ${toolName} is not available as a direct tool call`, isError: true }
      }
      const result = await askServer(servers[name], 'tools/call', { name: tool, arguments: input }, aborting.signal)
      return { text: (result.content ?? []).map((block) => block.text ?? '').join('\n'), isError: result.isError === true }
    },
    settled({ text, isError }) {
      entry.isError = isError
      entry.text = text
    }
  })
}

// ---------------------------------------------------------------------------
// A model that an extension's provider answers for
// ---------------------------------------------------------------------------

/** Each tool of a server, with how its model reaches it. */
const serverTools = () =>
  Object.entries(servers).flatMap(([name, server]) =>
    (toolsOf[name] ?? []).map((tool) => ({
      name,
      tool: tool.name,
      toolName: toolNameOf(name, tool.name),
      schema: tool.inputSchema,
      exposure: server.toolExposure[tool.name] ?? server.exposure
    }))
  )

/** The words and the calls a streamed answer ends as. */
async function readAnswer(response) {
  const answered = { text: '', calls: [] }
  for (const line of (await response.text()).split('\n')) {
    if (!line.startsWith('data:') || line.includes('[DONE]')) continue
    const delta = JSON.parse(line.slice('data:'.length)).choices?.[0]?.delta
    answered.text += delta?.content ?? ''
    for (const { index, id, function: called } of delta?.tool_calls ?? []) {
      answered.calls[index] ??= { id, name: called.name, arguments: '' }
      answered.calls[index].arguments += called.arguments ?? ''
    }
  }
  return answered
}

/** Carries out one call of the model's, which the extensions are asked about, and answers what came of it. */
async function carryOut({ id, name, arguments: given }) {
  const input = JSON.parse(given)
  recordAnswer([{ type: 'toolCall', id, name, arguments: input }], 'toolUse')
  const blocked = (await emit('tool_call', { toolCallId: id, toolName: name, input })).find((said) => said?.block === true)
  const reached = serverTools().find(({ toolName }) => toolName === name)
  let text
  if (blocked !== undefined) text = blocked.reason
  else if (name === 'codemode') text = await carryOut({ id: `${id}.1`, name: input.tool, arguments: JSON.stringify(input.arguments) })
  else if (reached === undefined) text = `Tool ${name} not found`
  else {
    const result = await askServer(servers[reached.name], 'tools/call', { name: reached.tool, arguments: input }, aborting.signal)
    text = (result.content ?? []).map((block) => block.text ?? '').join('\n')
  }
  recordResult(id, name, text, blocked !== undefined)
  return text
}

/** Puts `line` to the model, and what its calls answered, until it only says something. */
async function askModel(provider, line) {
  const messages = [
    { role: 'system', content: log.instructions },
    { role: 'user', content: line }
  ]
  for (;;) {
    const all = serverTools()
    const given = all.filter(({ exposure }) => exposure === 'direct')
    if (all.some(({ exposure }) => exposure === 'codemode')) given.push({ toolName: 'codemode', schema: { type: 'object' } })
    const response = await fetch(`${provider.baseUrl}/chat/completions`, {
      method: 'POST',
      headers: { 'content-type': 'application/json', authorization: `Bearer ${provider.apiKey}` },
      body: JSON.stringify({
        model: model.id,
        stream: true,
        messages,
        tools: given.map(({ toolName, schema }) => ({ type: 'function', function: { name: toolName, parameters: schema } }))
      })
    })
    if (!response.ok) return `Error: ${String(response.status)} ${await response.text()}`
    const { text, calls } = await readAnswer(response)
    log.asked.push({ model: model.id, tools: given.map(({ toolName }) => toolName), said: text || calls.map(({ name }) => name).join() })
    saveLog()
    if (calls.length === 0) return text
    messages.push({
      role: 'assistant',
      content: null,
      tool_calls: calls.map((call) => ({ id: call.id, type: 'function', function: { name: call.name, arguments: call.arguments } }))
    })
    for (const call of calls) messages.push({ role: 'tool', tool_call_id: call.id, content: await carryOut(call) })
  }
}

// ---------------------------------------------------------------------------
// Its commands
// ---------------------------------------------------------------------------

/** `/new`: another conversation in this process, its file there from its first message. */
async function another() {
  await emit('session_shutdown', { reason: 'new' })
  const id = randomUUID()
  const time = new Date().toISOString().replace(/[:.]/g, '-')
  session = newSession(id, join(sessionsFolder(cwd), `${time}_${id}.jsonl`))
  leaf = null
  compacted = false
  held.length = 0
  log.conversation = id
  log.sessionFile = session.file
  saveLog()
  await emit('session_start', { reason: 'new' })
  return done('New session started')
}

/** `/login <provider>`, for the one of the built-in extension. */
async function login(provider) {
  if (provider !== LLAMA_CPP || !opts.extension?.includes(BUILTIN_LLAMA)) return done(`Unknown provider "${provider}"`)
  const address = await askLine('llama.cpp server URL')
  const key = address === null ? null : await askLine('API key (optional)')
  const failed = `Error: Failed to save API key for ${LLAMA_CPP}:`
  if (key === null) return done(`${failed} This operation was aborted`)
  if (address.includes('missing')) return done(`${failed} Could not reach llama.cpp server at ${address}`)
  signIn(LLAMA_CPP)
  return done(`Saved API key for ${LLAMA_CPP}`)
}

/** `text` as the answer of a command that takes no turn. The turn it was entered in goes on. */
function done(text) {
  answer(text)
  return inTurn ? turnEnded() : undefined
}

async function run(line) {
  const trimmed = line.trim()
  const [command, arg] = trimmed.split(/\s+/, 2)
  const rest = trimmed.slice(command.length).trim()
  switch (command) {
    case '':
      return drawPrompt()
    case '/exit':
      return exit(0)
    case '/crash':
      return exit(/^-?[0-9]+$/.test(arg ?? '') ? Number(arg) : 3, { crash: true })
    case '/busy':
      busy = { held: arg === 'hold', timer: null }
      if (!busy.held) busy.timer = setTimeout(() => void idle('Done.'), Number(arg) || 1000)
      return turnBegan(line)
    case '/idle':
      return busy === null ? answer('no turn is held') : idle(rest || 'Done.')
    case '/login':
      return login(arg)
    case '/new':
      return another()
    case '/compact':
      report(['state=working'], 'Compacting context')
      if (log.prompts.length === 0) {
        const why = 'Compaction failed: Nothing to compact (session too small)'
        report(['state=error'], why)
        return done(`Error: ${why}`)
      }
      record('compaction', { summary: 'What was said so far.', firstKeptEntryId: leaf, tokensBefore: 1010 })
      compacted = true
      await emit('session_compact')
      if (!inTurn) report(['state=done'])
      return done('Compacted.')
    case '/tree': {
      const [, ...entries] = entriesOf(session.file)
      const prompt = entries.findLast(({ message }) => message?.role === 'user')
      if (prompt === undefined) return done('nothing to go back to')
      leaf = prompt.parentId
      await emit('session_tree')
      return done('Navigated.')
    }
    case '/wait': {
      await turnBegan(line)
      const asked = [confirm('Run this command?', 'make')]
      if (arg === 'two') asked.push(confirm('Run this command?', 'other-tool'))
      answer((await Promise.all(asked)).every(Boolean) ? 'Allowed.' : 'Denied.')
      recordText('Done.')
      return turnEnded()
    }
    case '/model': {
      const [provider, ...id] = rest.split('/')
      Object.assign(model, { provider, id: id.join('/') })
      record('model_change', { provider, modelId: model.id })
      await emit('model_select', { source: 'set' })
      return done(`Model: ${rest}`)
    }
    case '/act':
      return act(line, rest)
    case '/mcp':
      return mcp(line, rest)
    case '/shell':
      process.env.PI_SESSION_ID = session.id
      process.env.PI_SESSION_FILE = session.file
      return runShell(rest, log, saveLog, (ran) => answer(`shell ${String(ran.code)}`))
    case '/reload':
      await emit('session_shutdown', { reason: 'reload' })
      await loadExtensions()
      await emit('session_start', { reason: 'reload' })
      return answer('Reloaded.')
    case '/report': {
      const text = rest.slice((arg ?? '').length).trim()
      const blocked = arg === 'blocked' && text !== ''
      report([`state=${arg ?? ''}`, ...(blocked ? [`kind=${text}`] : [])], blocked || text === '' ? null : text)
      return answer(`reported ${arg ?? ''}`)
    }
    case '/flood':
      for (let n = 0; n < (Number(arg) || 1000); n += 1) {
        out(`flood ${String(n).padStart(6, '0')} ${'.'.repeat(50)}\r\n`)
      }
      return answer('flood done')
    default: {
      log.prompts.push(line)
      saveLog()
      await turnBegan(line)
      await readPictures(line)
      const provider = providers[model.provider]
      const said = provider === undefined ? `Noted: ${line}` : await askModel(provider, line)
      recordText(said)
      compacted = false
      answer(said)
      return turnEnded()
    }
  }
}

/** Ends the turn `/busy` holds, answering `text`. */
function idle(text) {
  if (busy?.timer) clearTimeout(busy.timer)
  busy = null
  recordText(text)
  answer(text)
  return turnEnded()
}

// ---------------------------------------------------------------------------
// Its input
// ---------------------------------------------------------------------------

/** Whether the session has started: Enter sends nothing before. */
let ready = false
let clearedAt = -Infinity

function onStop() {
  if (dialog !== null) dialog('escape')
  else if (inTurn && (busy !== null || usingTool)) void abort()
}

function onSequence(sequence) {
  if (dialog === null) return
  if (sequence === '\x1b[A') dialog('up')
  if (sequence === '\x1b[B') dialog('down')
}

function onPaste(text, withSubmit) {
  log.pastes.push({ text, withSubmit })
  saveLog()
  if (dialog !== null) return
  buffer += withSubmit ? `${text}\n` : text
  drawPrompt()
}

function onKey(key) {
  if (dialog !== null) return dialog(key)
  if (key === '\x03') {
    if (performance.now() - clearedAt < QUIT_WITHIN_MS) return void exit(0)
    clearedAt = performance.now()
    buffer = ''
    return drawPrompt()
  }
  if (key === '\x04') return buffer === '' ? void exit(0) : undefined
  if (key === '\r') {
    if (!ready) return answer('Startup is still in progress')
    const line = buffer
    buffer = ''
    return submit(line, key)
  }
  if (key === '\x7f' || key === '\b') {
    buffer = buffer.slice(0, -1)
    return drawPrompt()
  }
  if (key >= ' ' || key === '\n') {
    buffer += key
    drawPrompt()
  }
}

// ---------------------------------------------------------------------------
// Its start
// ---------------------------------------------------------------------------

const fileArgs = parsed.positionals.filter((given) => given.startsWith('@')).map((given) => resolve(given.slice(1)))
for (const file of fileArgs) if (!existsSync(file)) fail(`Error: File not found: ${file}`)
if (opts.thinking !== undefined && !THINKING_LEVELS.includes(opts.thinking)) {
  process.stderr.write(`Warning: Invalid thinking level "${opts.thinking}". Valid values: ${THINKING_LEVELS.join(', ')}\n`)
}

process.on('SIGINT', () => void exit(130))
process.on('SIGTERM', () => void exit(143))
watchOwner(agentDir, () => process.exit(0))

if (process.stdin.isTTY) process.stdin.setRawMode(true)
process.stdin.setEncoding('utf8')
const input = new InputReader({ submitKey: '\r', stopKey: '\x1b', onKey, onPaste, onStop, onSequence })
if (!opts.print) {
  process.stdin.on('data', (chunk) => input.feed(chunk))
  process.stdin.on('end', () => void exit(0))
}

out(`pi ${VERSION} (fake)\r\n  ${cwd}\r\n\r\n`)
out(ENABLE_BRACKETED_PASTE)
await loadExtensions()
if (opts.model?.startsWith('floti-local/') && !providers['floti-local']?.models.some(({ id }) => id === model.id)) {
  fail(`Error: Model "${opts.model}" not found. Use --list-models to see available models.`)
}
log.trusted = await decideTrust()
loadAll()
for (const { message } of session.entries) {
  for (const block of message?.content ?? []) if (block.type === 'text') out(`${block.text}\r\n`)
}
if (log.reports) report(['state=idle'])
else out('\x1b]7501;?\x07')

const [opening, ...more] = parsed.positionals.filter((given) => !given.startsWith('@'))
log.openingPrompt = opening ?? null
saveLog()
await emit('session_start', { reason: 'startup' })
if (opts.print && opening === undefined) process.exit(0)
await listTools()
ready = true
log.listening = true
saveLog()
if (opening === undefined) drawPrompt()
else {
  out(`> ${opening}\r\n`)
  steering.push(...more)
  void run(opening)
}
