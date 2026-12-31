// A stand-in for a second agent CLI, shaped unlike `claude`, used by the Floti
// host's tests of anything that must not assume Claude Code: the contract
// suite runs every scenario against it, and a parent on one backend starts
// children on the other. It does what a test can observe of such a CLI,
// deterministically and with no network:
//
// - `--version` and `--help`. `FAKE_AGENT_VERSION` changes the version it
//   reports (the default is 1.4.0).
// - The opening prompt is a positional argument, the last one, with no `--`
//   before it (a prompt that starts with a dash needs one). It is the first
//   turn. One that starts with `/` is the command it names, taken as a line
//   typed at its prompt is: `/busy hold` opens a turn that lasts until `/idle`.
// - Agent tools come from its own flag, `--tools-config <file>`: a JSON
//   document `{ "servers": [{ "name", "url", "bearer" }] }`, a list rather than
//   Claude Code's map, with the token as `bearer` and not in a header. A file
//   that is not there or is not JSON fails the run at once.
// - `--model <name>` and `--instructions-file <file>`, whose text it reads and
//   logs as `instructions`. It has no effort setting: `--effort` is an unknown
//   option, as it is for any agent without one.
// - It has no permission flags of its own. Its rules are decided by a hook
//   program, as Codex's and Antigravity's are: `--hooks-config <file>` names a
//   JSON document `{ "command": "<program>", "args": [...] }`, and it runs that
//   program with one event on its input, in Floti's own format (`floti hook
//   floti`), at every point a real agent's hooks run: when it starts, when a
//   turn begins, before each of its tools, after one, when it waits on a
//   person and when a turn ends. Its environment, `FLOTI_LAUNCH_DIR` included,
//   is passed on. The answer before a tool is `{"answer":"allow"|"ask"|"deny"}`
//   or nothing; nothing, a hook that fails, or an answer it cannot read is no
//   allow, and it asks. Without the flag it runs no hook and asks before every
//   tool. Each run is logged in `hooks` as `{ event, answer, runs }`. With a hook it
//   writes no status reports of its own (OSC 7501) as its turns move: its
//   status is the hook's. Without one, or with `--status-reports`, it reports
//   each move itself; at a turn's end it runs its hook first and reports idle
//   after, once it is back at its prompt and reads what is typed. A number in
//   `<home>/hook-delay-ms` makes each hook run take that much longer, as a
//   slow hook program does: the agent reads nothing meanwhile. While
//   `<home>/hold-turn-end-hook` exists, a turn-end hook that has run does not
//   return, as a hook program that is slow to exit after it has told its
//   status. While `<home>/hold-reading` exists, each time a turn has ended, its
//   hook has run and it has said it is idle, it reads nothing more until the
//   file is gone, as a loaded machine that does not schedule it at once. Either
//   way what is typed meanwhile arrives in one read.
// - `--conversation <id>` names a new conversation; `--continue <id>` reopens
//   one, and succeeds only in the folder it was recorded in. A prompt given
//   with `--continue` is the next turn: it is answered and logged as
//   `openingPrompt`, with `resumed` true.
// - An interactive run draws a prompt, echoes what is typed and writes the
//   conversation record `<home>/conversations/<id>.json`.
//
// Everything it was given, loaded and received is written to
// `<home>/fake-agent/<pid>.json` in the shared run-log shape (`common.mjs`), so
// a test can assert what reached the session without reading the screen. It
// logs the launch folder it was told of (`FLOTI_LAUNCH_DIR`) as `launchDir`.
// `<home>` is `OTHER_AGENT_HOME`, or `~/.other-agent`.
//
// An interactive run exits once the test process that owns it is gone: the one
// a `test-owner` file names in its home or a folder above it (`watchOwner` in
// `common.mjs`).
//
// Its input is its own and unlike Claude Code's: it asks its terminal for
// bracketed paste and takes a paste as one block whose newlines do not submit,
// but it submits on LF (a typed CR still submits, as Enter does) and its stop
// key is Ctrl-X, which ends a running turn; Escape does nothing. An LF that
// arrives in the same read as a paste's end is part of the paste, so a host
// that wants the paste submitted presses LF in a read of its own after a pause.
// Text submitted while a turn runs is queued and taken as the next turn once
// that one ends. The run log records each (`pastes`, `submitKeys`, `prompts`,
// `queued`, `interrupts`; `common.mjs`).
//
// Commands typed at its prompt:
//   /exit        exit 0
//   /crash [code]  exit with code, 3 when none; a crash with a large code, such as
//                  /crash -1073741819 (0xC0000005 on Windows), ends the way a
//                  crashed Windows program does
//   /busy <ms>   run a turn for that long, or until Ctrl-X, reporting
//                `working` and then `idle` (its hook, or OSC 7501 without one)
//   /busy hold   run a turn until `/idle` is typed or Ctrl-X is pressed
//   /idle        end the oldest turn `/busy hold` began and answer `Done.`
//   /wait        report `blocked permission` (its hook, or OSC 7501 without
//                one) and hold
//                at its own prompt until y or n is pressed; everything else
//                typed, pasted or pressed is ignored until then
//   /act <kind> <target>  one of its tools, as its model would call it, as a
//                turn: `read <path>`, `write <path>`, `run <command line>` or
//                `fetch <url>`. Its hook decides first: allowed, it carries the
//                tool out (a write writes the file; a read, a run and a fetch
//                are recorded and reach nothing, so a test touches no network);
//                refused, it answers `Refused.`; asked, it holds at its own
//                prompt as `/wait` does, and y carries it out. Each is logged
//                in `actions` as `{ kind, target, answer, outcome }`, the
//                outcome `ran`, `refused`, `allowed` (by a person) or
//                `declined`, null while it is asked.
//   /mcp <server> <tool> [json]  call a tool of a server its tools config
//                named, as a turn, with the JSON object as its arguments, its
//                hook deciding first as for `/act`, and answer the tool's text.
//                Each call is logged in `mcpCalls` as `{ server, tool,
//                arguments, answer, isError, text }`.
//   /shell <command>  run the command in the shell with the session's own
//                environment and folder, and answer `shell <exit code>`. It is
//                the person's own shell escape, as Claude Code's `!` is: no
//                tool, so no hook asks about it. Its output and exit code are
//                logged in `shell`.
//   /report <state> [text]  write the program status a CLI with no MCP tools
//                reports itself with (OSC 7501): `/report working`,
//                `/report idle`, `/report done All fixed.`, `/report blocked
//                permission` (the text is the kind: permission, question or
//                auth) and `/report error It broke.`. The text is the report's
//                message, base64 as the protocol has it.
//   /flood <n>   write n numbered lines (`flood 000000 ...`) at once, then
//                answer `flood done`
//   anything else  is a prompt: a turn, recorded and answered

import { spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join, resolve } from 'node:path'
import {
  ENABLE_BRACKETED_PASTE,
  fakeVersion,
  holdReading,
  hookEnd,
  InputReader,
  parseArgv,
  RunLog,
  runShell,
  UsageError,
  watchOwner
} from './common.mjs'

const BACKEND = 'other-agent'
const VERSION = fakeVersion('1.4.0')
const argv = process.argv.slice(2)
const out = (text) => process.stdout.write(text)

/** Its options, as its parser declares them. */
const OPTION_SPEC = (() => {
  const options = {}
  const add = (spellings, key, arity) => {
    for (const spelling of spellings) options[spelling] = { key, arity }
  }
  add(['-V', '--version'], 'version', 'flag')
  add(['-h', '--help'], 'help', 'flag')
  add(['--conversation'], 'conversation', 'value')
  add(['--continue'], 'continue', 'value')
  add(['--title'], 'title', 'value')
  add(['--model'], 'model', 'value')
  add(['--instructions-file'], 'instructionsFile', 'value')
  add(['--tools-config'], 'toolsConfig', 'value')
  add(['--hooks-config'], 'hooksConfig', 'value')
  add(['--status-reports'], 'statusReports', 'flag')
  return { options, commands: [] }
})()

let parsed
try {
  parsed = parseArgv(argv, OPTION_SPEC)
} catch (err) {
  if (!(err instanceof UsageError)) throw err
  process.stderr.write(`error: ${err.message}\n`)
  process.exit(1)
}
const opts = parsed.options

if (opts.version) {
  out(`other-agent ${VERSION}\n`)
  process.exit(0)
}

if (opts.help) {
  out(
    [
      'Usage: other-agent [options] [prompt]',
      '',
      'Arguments:',
      '  prompt                      What to start with',
      '',
      'Options:',
      '  --conversation <id>         Name the new conversation',
      '  --continue <id>             Reopen a conversation',
      '  --title <text>              Title the conversation',
      '  --model <model>             Model to use',
      '  --instructions-file <file>  Add the file to its instructions',
      '  --tools-config <file>       Load agent tool servers from a JSON file',
      '  --hooks-config <file>       Run the hook program a JSON file names',
      '  --status-reports            Report its status itself, hook or not',
      '  -V, --version               Print the version',
      '  -h, --help                  Print this help',
      ''
    ].join('\n')
  )
  process.exit(0)
}

if (parsed.positionals.length > 1) {
  process.stderr.write(
    `error: too many arguments. Expected 1 argument but got ${String(parsed.positionals.length)}.\n`
  )
  process.exit(1)
}

const home = (process.env.OTHER_AGENT_HOME ?? '').trim() || join(homedir(), '.other-agent')
const cwd = process.cwd()
const onWindows = process.platform === 'win32'
const sameDir = (a, b) => (onWindows ? a.toLowerCase() === b.toLowerCase() : a === b)

const reopened = opts.continue
const conversation = reopened ?? opts.conversation ?? `other-${String(process.pid)}`
const conversationFile = join(home, 'conversations', `${conversation}.json`)

const runLog = new RunLog(home, {
  backend: BACKEND,
  argv,
  conversation,
  resumed: reopened !== undefined,
  title: opts.title ?? null,
  model: opts.model ?? null,
  instructions: null,
  launchDir: (process.env.FLOTI_LAUNCH_DIR ?? '').trim() || null,
  hooks: [],
  actions: [],
  mcpCalls: []
})
const log = runLog.data
const saveLog = () => runLog.save()

/** Fails the run with a message, then exit 1. */
function fail(message) {
  process.stderr.write(`error: ${message}\n`)
  log.exitCode = 1
  saveLog()
  process.exit(1)
}

/** Reads a JSON file an option named, failing the run as the CLI does when it cannot. */
function readJsonOption(what, name) {
  const file = resolve(cwd, name)
  if (!existsSync(file)) fail(`${what} not found: ${file}`)
  try {
    return JSON.parse(readFileSync(file, 'utf8'))
  } catch {
    return fail(`${what} is not valid JSON: ${file}`)
  }
}

/** Each server its tools config named, with its address and token. */
const servers = {}

function loadToolServers() {
  if (opts.toolsConfig === undefined) return
  const document = readJsonOption('tools config', opts.toolsConfig)
  for (const server of document?.servers ?? []) {
    servers[server.name] = { url: server.url, bearer: server.bearer }
    log.mcpServers[server.name] = { url: server.url, bearer: server.bearer }
  }
}

/** The hook program and its arguments, or null with none given. */
let hookCommand = null

function loadHooks() {
  if (opts.hooksConfig === undefined) return
  const document = readJsonOption('hooks config', opts.hooksConfig)
  if (typeof document?.command !== 'string' || !Array.isArray(document.args)) {
    fail(`hooks config names no command: ${resolve(cwd, opts.hooksConfig)}`)
  }
  hookCommand = { command: document.command, args: document.args.map(String) }
}

function openConversation() {
  if (reopened !== undefined) {
    let recorded
    try {
      recorded = JSON.parse(readFileSync(conversationFile, 'utf8'))
    } catch {
      recorded = null
    }
    if (recorded === null || !sameDir(recorded.cwd, cwd)) {
      fail(`no conversation ${reopened} in this folder`)
    }
    return
  }
  mkdirSync(join(home, 'conversations'), { recursive: true })
  writeFileSync(conversationFile, JSON.stringify({ id: conversation, cwd, title: opts.title ?? null }))
}

/** Reads the instructions file it was given, which a bad path fails the run on. */
function loadInstructions() {
  if (opts.instructionsFile === undefined) return
  const file = resolve(cwd, opts.instructionsFile)
  if (!existsSync(file)) fail(`instructions file not found: ${file}`)
  log.instructions = readFileSync(file, 'utf8')
}

loadToolServers()
loadHooks()
loadInstructions()
openConversation()
log.openingPrompt = parsed.positionals[0] ?? null

// ---------------------------------------------------------------------------
// The hook
// ---------------------------------------------------------------------------

/** How much longer each hook run takes: `<home>/hook-delay-ms`, or none. */
function hookDelayMs() {
  try {
    return Number(readFileSync(join(home, 'hook-delay-ms'), 'utf8').trim()) || 0
  } catch {
    return 0
  }
}

/**
 * Runs the hook for `event` (Floti's format: `{ event, ... }`, to which the
 * conversation and its pid are added) and answers what it said: `allow`,
 * `ask`, `deny` or `none`. With no hook it answers `none`; exit 2 is a deny,
 * and a hook that fails otherwise, or prints what is not an answer, is `none`
 * too, which is never an allow.
 */
function runHook(event) {
  if (hookCommand === null) return 'none'
  const input = JSON.stringify({ ...event, conversation, pid: process.pid })
  const ran = spawnSync(hookCommand.command, hookCommand.args, {
    input,
    encoding: 'utf8',
    env: process.env,
    windowsHide: true
  })
  const delay = hookDelayMs()
  // Blocks as the hook program would: nothing typed is read meanwhile.
  if (delay > 0) Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, delay)
  if (event.event === 'turn-end') holdReading(join(home, 'hold-turn-end-hook'))
  let answer = ran.status === 2 ? 'deny' : 'none'
  if (ran.error === undefined && ran.status === 0) {
    const printed = (ran.stdout ?? '').trim()
    if (printed !== '') {
      try {
        const word = JSON.parse(printed).answer
        if (['allow', 'ask', 'deny'].includes(word)) answer = word
      } catch {
        // Not an answer.
      }
    }
  }
  log.hooks.push({ event: event.event, answer, runs: [hookEnd(ran)] })
  saveLog()
  return answer
}

let exiting = false
/** The code `/crash <code>` ends with: the one given, 3 when none or not a whole number. */
function crashCode(arg) {
  return /^-?[0-9]+$/.test(arg ?? '') ? Number(arg) : 3
}

function exit(code) {
  if (exiting) return
  exiting = true
  log.exitCode = code
  saveLog()
  process.exit(code)
}

// ---------------------------------------------------------------------------
// The screen
// ---------------------------------------------------------------------------

let buffer = ''
/** What a y or n at its own prompt answers, or null while it asks nothing. */
let question = null
/** The `/busy` turns in progress, oldest first: `{ held, timer }`. */
const runningTurns = []
/** Lines typed while a turn ran, to be taken as the next turns. */
const queuedLines = []
/** Whether a turn of its own tools (`/act`, `/mcp`) is out. */
let toolTurn = false

const drawPrompt = () => out(`\r\x1b[2K other> ${buffer.replaceAll('\n', '\r\n  ')}`)

function answer(text) {
  out(`\r\n${text}\r\n\r\n`)
  drawPrompt()
}

/** Writes the program status a CLI with no MCP tools reports itself with (OSC 7501). */
const writeReport = (fields) => out(`\x1b]7501;${fields.join(':')}\x07`)

/**
 * Reports a turn's status as it moves. With a hook it writes nothing: an
 * agent with hooks tells its status through them, so the status Floti shows
 * is the hook's alone, unless `--status-reports` asks for both. `/report`
 * still writes what it is told.
 */
const reportStatus = (fields) => {
  if (hookCommand === null || opts.statusReports) writeReport(fields)
}

/**
 * A turn is over: its hook runs, then it says it is idle (with `report`, as a
 * turn that said it was working does), then it is back at its prompt, once
 * `<home>/hold-reading` lets it.
 */
function turnEnded({ report = true } = {}) {
  runHook({ event: 'turn-end' })
  if (report) reportStatus(['state=idle'])
  holdReading(join(home, 'hold-reading'))
}

/** Whether a turn is in progress, so a line typed now waits for it. */
const busy = () => runningTurns.length > 0 || toolTurn

/** Ends a `/busy` turn, answers `text`, and takes the lines that waited for it. */
function endTurn(turn, text) {
  const at = runningTurns.indexOf(turn)
  if (at < 0) return
  runningTurns.splice(at, 1)
  if (turn.timer !== null) clearTimeout(turn.timer)
  if (runningTurns.length === 0) {
    turnEnded()
  }
  answer(text)
  drainQueue()
}

/** Takes the lines typed during a turn as turns, one at a time, once idle. */
function drainQueue() {
  while (queuedLines.length > 0 && question === null && !busy()) run(queuedLines.shift())
}

/**
 * A line the user submitted with `key`: taken at once, or queued behind a
 * turn in progress. `/idle` is how a test ends a held turn, so it is never
 * queued.
 */
function submit(line, key) {
  log.received.push(line)
  log.submitKeys.push(key)
  if (busy() && !/^\/idle\b/.test(line.trim())) {
    queuedLines.push(line)
    log.queued.push(line)
    saveLog()
    return
  }
  saveLog()
  run(line)
}

/**
 * Holds at its own prompt with `prompt` until y or n, reporting it waits on
 * a person, and calls `answered(yes)` with the key.
 */
function ask(prompt, answered) {
  reportStatus(['state=blocked', 'kind=permission'])
  runHook({ event: 'blocked', blocked: 'permission' })
  out(`\r\n${prompt} (y/n)`)
  question = answered
}

/**
 * One of its tools, `tool` in Floti's format, as a turn: its hook decides,
 * then `perform` carries it out unless it was refused or declined. `settle`
 * is called with the outcome (`ran`, `refused`, `allowed` or `declined`) and
 * whatever `perform` resolved to.
 */
function useTool(tool, describe, entry, perform, settle) {
  toolTurn = true
  reportStatus(['state=working'])
  runHook({ event: 'prompt' })
  const decided = runHook({ event: 'tool', tool })
  entry.answer = decided
  saveLog()
  const failed = (error) => ({ failed: String(error?.message ?? error) })
  // Synchronous unless `perform` is not, so keys typed after an answer are
  // taken once the turn is over and not queued behind it.
  const finish = (outcome) => {
    const carried = outcome === 'ran' || outcome === 'allowed'
    const close = (result) => {
      if (carried) runHook({ event: 'after-tool' })
      toolTurn = false
      turnEnded()
      settle(outcome, result)
      drainQueue()
    }
    if (!carried) return close(null)
    let result
    try {
      result = perform()
    } catch (error) {
      return close(failed(error))
    }
    if (result instanceof Promise) result.then(close, (error) => close(failed(error)))
    else close(result)
  }
  if (decided === 'allow') return finish('ran')
  if (decided === 'deny') return finish('refused')
  // Ask, or no answer: it has no judge of its own, so it asks.
  ask(`Allow ${describe}?`, (yes) => finish(yes ? 'allowed' : 'declined'))
}

/** The shell its run tool uses, as Floti's format names it. */
const SHELL = onWindows ? 'cmd' : 'posix'

/** `/act <kind> <target>`: one of its own tools. */
function act(rest) {
  const space = rest.indexOf(' ')
  const kind = space < 0 ? rest : rest.slice(0, space)
  const target = space < 0 ? '' : rest.slice(space + 1).trim()
  const tools = {
    read: { kind: 'read', path: target },
    write: { kind: 'write', path: target },
    run: { kind: 'command', line: target, shell: SHELL, cwd },
    fetch: { kind: 'fetch', url: target }
  }
  const tool = tools[kind]
  if (tool === undefined || target === '') {
    return answer('usage: /act read|write|run|fetch <target>')
  }
  const entry = { kind, target, answer: null, outcome: null }
  log.actions.push(entry)
  saveLog()
  const perform = () => {
    if (kind === 'write') writeFileSync(resolve(cwd, target), `written by ${BACKEND}\n`)
    return null
  }
  useTool(tool, `${kind} ${target}`, entry, perform, (outcome) => {
    entry.outcome = outcome
    saveLog()
    answer(outcome === 'refused' || outcome === 'declined' ? 'Refused.' : 'Done.')
  })
}

/**
 * POSTs a JSON-RPC tools/call of `tool` with `args` to `server`, and resolves
 * to `{ text, isError }` from its answer, plain JSON or an event stream.
 */
async function callTool(server, tool, args) {
  const response = await fetch(server.url, {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      accept: 'application/json, text/event-stream',
      authorization: `Bearer ${server.bearer}`
    },
    body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: tool, arguments: args } })
  })
  const body = await response.text()
  const messages = []
  const take = (data) => {
    try {
      messages.push(JSON.parse(data))
    } catch {
      // A line that is not a message is not one.
    }
  }
  if ((response.headers.get('content-type') ?? '').includes('text/event-stream')) {
    for (const block of body.split(/\r?\n\r?\n/)) {
      const data = block
        .split(/\r?\n/)
        .filter((line) => line.startsWith('data:'))
        .map((line) => line.slice('data:'.length).trim())
        .join('')
      if (data !== '') take(data)
    }
  } else {
    take(body)
  }
  const answered = messages.find((message) => message.id === 1)
  if (answered === undefined) return { text: `The server answered ${String(response.status)}.`, isError: true }
  if (answered.error !== undefined) return { text: String(answered.error.message), isError: true }
  const blocks = answered.result?.content ?? []
  return { text: blocks.map((block) => block.text ?? '').join('\n'), isError: answered.result?.isError === true }
}

/** `/mcp <server> <tool> [json]`: a call of a tool its tools config named. */
function mcp(rest) {
  const words = /^(\S+)\s+(\S+)\s*(.*)$/.exec(rest)
  if (words === null) return answer('usage: /mcp <server> <tool> [json]')
  const [, serverName, tool, argumentsText] = words
  let args = {}
  if (argumentsText !== '') {
    try {
      args = JSON.parse(argumentsText)
    } catch {
      return answer(`mcp: the arguments are not JSON: ${argumentsText}`)
    }
  }
  const entry = { server: serverName, tool, arguments: args, answer: null, isError: null, text: null }
  log.mcpCalls.push(entry)
  saveLog()
  const server = servers[serverName]
  const perform = () =>
    server === undefined ? { text: `No MCP server named ${serverName}.`, isError: true } : callTool(server, tool, args)
  useTool({ kind: 'tool', server: serverName, name: tool }, `${serverName}.${tool}`, entry, perform, (outcome, result) => {
    const called = result ?? { text: 'Refused.', isError: true }
    entry.isError = result?.failed !== undefined ? true : called.isError
    entry.text = result?.failed ?? called.text
    saveLog()
    answer(entry.text)
  })
}

/** Takes `line` as a command or a prompt. */
function run(line) {
  const trimmed = line.trim()
  const [command, arg] = trimmed.split(/\s+/, 2)
  const rest = trimmed.slice(command.length).trim()
  if (command === '/exit') return exit(0)
  if (command === '/crash') return exit(crashCode(arg))
  if (command === '/busy') {
    if (runningTurns.length === 0) {
      reportStatus(['state=working'])
      runHook({ event: 'prompt' })
    }
    const turn = { held: arg === 'hold', timer: null }
    runningTurns.push(turn)
    if (!turn.held) turn.timer = setTimeout(() => endTurn(turn, 'Done.'), Number(arg) || 1000)
    return
  }
  if (command === '/idle') {
    const turn = runningTurns.find((running) => running.held)
    if (turn === undefined) return answer('no turn is held')
    endTurn(turn, 'Done.')
    return
  }
  if (command === '/wait') {
    ask('Allow fake tool?', (yes) => {
      turnEnded()
      answer(yes ? 'Allowed.' : 'Denied.')
    })
    return
  }
  if (command === '/act') return act(rest)
  if (command === '/mcp') return mcp(rest)
  if (command === '/shell') {
    runShell(rest, log, saveLog, (ran) => answer(`shell ${String(ran.code)}`))
    return
  }
  if (command === '/report') {
    const [, state, ...words] = trimmed.split(/\s+/)
    const text = words.join(' ')
    const fields = [`state=${state ?? ''}`]
    if (state === 'blocked' && text !== '') fields.push(`kind=${text}`)
    else if (text !== '') fields.push(`msg=${Buffer.from(text, 'utf8').toString('base64')}`)
    writeReport(fields)
    return answer(`reported ${state ?? ''}`)
  }
  if (command === '/flood') {
    const lines = Number(arg) || 1000
    const all = []
    for (let n = 0; n < lines; n += 1) all.push(`flood ${String(n).padStart(6, '0')} ${'.'.repeat(50)}\r\n`)
    out(all.join(''))
    return answer('flood done')
  }
  if (trimmed === '') return drawPrompt()
  log.prompts.push(line)
  saveLog()
  runHook({ event: 'prompt' })
  answer(`Noted: ${line}`)
  turnEnded({ report: false })
}

/** Ctrl-X, its stop key: it ends the oldest turn in progress. */
function onStop() {
  if (question !== null || runningTurns.length === 0) return
  log.interrupts += 1
  saveLog()
  endTurn(runningTurns[0], 'Interrupted.')
}

/** A paste: one block into the prompt, newlines and all, submitting nothing. */
function onPaste(text, withSubmit) {
  log.pastes.push({ text, withSubmit })
  saveLog()
  if (question !== null) return
  // A submit key that came with the paste is part of it, as a line break.
  buffer += withSubmit ? `${text}\n` : text
  drawPrompt()
}

function onKey(key) {
  if (question !== null) {
    if (key !== 'y' && key !== 'n') return
    const answered = question
    question = null
    log.answers.push(key)
    saveLog()
    answered(key === 'y')
    return drainQueue()
  }
  if (key === '\x03' || (key === '\x04' && buffer === '')) return exit(0)
  if (key === '\r' || key === '\n') {
    const line = buffer
    buffer = ''
    return submit(line, key)
  }
  if (key === '\x7f' || key === '\b') {
    buffer = buffer.slice(0, -1)
    return drawPrompt()
  }
  if (key >= ' ') {
    buffer += key
    out(key)
  }
}

process.on('SIGINT', () => exit(130))
process.on('SIGTERM', () => exit(143))
// The test that owns this run is gone (crashed or killed), so nothing will end
// it: it ends itself, as closing it would.
watchOwner(home, () => exit(0))

saveLog()
runHook({ event: 'start' })
out(
  `\x1b[2J\x1b[H* Other Agent ${VERSION} (fake)\r\n` +
    `  ${cwd}\r\n` +
    (reopened !== undefined ? `  Reopened ${conversation}\r\n` : '') +
    '\r\n'
)
out(ENABLE_BRACKETED_PASTE)
if (log.openingPrompt !== null) {
  out(` other> ${log.openingPrompt}\r\n`)
  if (log.openingPrompt.trim().startsWith('/')) {
    run(log.openingPrompt)
  } else {
    runHook({ event: 'prompt' })
    answer(`Noted: ${log.openingPrompt}`)
    runHook({ event: 'turn-end' })
  }
} else {
  drawPrompt()
}

if (process.stdin.isTTY) process.stdin.setRawMode(true)
process.stdin.setEncoding('utf8')
// Escape sequences (arrows, focus reports) are dropped whole. Its submit key
// is LF and its stop key Ctrl-X.
const input = new InputReader({ submitKey: '\n', stopKey: '\x18', onKey, onPaste, onStop })
process.stdin.on('data', (chunk) => input.feed(chunk))
process.stdin.on('end', () => exit(0))
log.listening = true
saveLog()
