// A stand-in for the Antigravity CLI (`agy`), shaped as 1.6.0 was measured in
// the re-proof: everything a test can observe of it, deterministically and
// with no network, so the host's tests never run the real one.
//
// - It refuses to start without FLOTI_ANTIGRAVITY_STATE_DIR, the state root a
//   test gives it in place of `~/.gemini/antigravity-cli`, so no test can
//   reach the real one. Its run log is `<state>/fake-agent/<pid>.json`, in the
//   shared shape (`common.mjs`), written with its argv before anything else
//   it does, a hook included.
// - `--version` prints `1.6.0` (a `fake-version` file in the state root, else
//   `FAKE_AGENT_VERSION`, changes it). `--help` and `login --help` list the
//   flags, modes, efforts and `--status` Floti passes, for `pnpm agent-check`
//   run against the fake.
// - `login --status`, as 1.6.0 answers it: exit 0 and `Signed in as
//   <account> (Google OAuth).`; with a `fake-signed-out` file in the state
//   root exit 1 and `Error: not signed in; run 'agy login' to sign in`; with
//   a `fake-offline` file exit 1 and `Error: could not verify saved
//   credentials: …`; while a `fake-login-hang` file is there it never answers.
// - `models`, its catalog as 1.6.0 lists it, one `<model>-<effort>` id (or a
//   bare model) a line (`CATALOG`), or what a `fake-models.txt` file holds.
//   With `fake-offline` it prints `Fetching available models... Error: timed
//   out waiting for available models` and exits 1 at once (the real one
//   takes 10.3 s). While a `fake-models-hang` file is there it never
//   answers, and starts a process that holds its output open; it writes its
//   own pid and that process's to `fake-models-hang.pids`.
//   Each `--version`, `login` and `models` asked is a line of
//   `fake-asks.log`.
// - Onboarding is its own state, `cache/onboarding.json`: without it (or
//   with both of its flags false) the TUI opens on the colour-scheme screen,
//   writes no report, and waits there; Enter finishes onboarding, writes the
//   record and goes on. It is logged as `onboardingShown`.
// - Options: `--add-dir <dir>` (any number), `--settings <file>` (settings
//   for this session only, never saved), `--no-server`, `--mode
//   accept-edits|auto|plan` (anything else is refused, exit 1),
//   `--model <id>`, `--effort <level>`, `-i/--prompt-interactive <prompt>`
//   (the first turn), `--conversation <id>`. An effort the model lacks is
//   refused by name, exit 1, with 1.6.0's message (`MODEL_EFFORTS`, read off its catalog). An unknown option is refused as
//   a usage error (exit 2), and so is `-p` (print mode): the fake has only
//   its TUI.
// - Its mode: `--mode`, else the settings' `agentMode` (`""` is Default),
//   else Auto, agy's own default.
// - Folder trust: a working folder the settings' `trustedWorkspaces` do not
//   name shows the trust question first, and nothing else happens until it
//   is answered (`y` or Enter trusts it for this run). It is logged as
//   `trustAsked`.
// - What it loads: from its working folder up to the repository's root
//   (`.git`), else the working folder alone, `AGENTS.md`, `GEMINI.md` and
//   `.agents/{rules,skills}`, outermost first; from each `--add-dir` folder
//   (and nothing above it) the same, and `.agents/hooks.json` and
//   `.agents/mcp_config.json`. It logs its instructions with its walk's
//   first, then the `--add-dir` folders', each folder's instruction files
//   then its always-on rules' bodies (agy's own order was not measured, and
//   no test relies on this one), then the skills it
//   found as `- \`<name>\`: <description> (<path of its SKILL.md>)`; the
//   skills are in `skills` too. MCP servers are `mcpServers` in
//   `mcp_config.json`, each `{ url, headers }`; the bearer is read from the
//   `Authorization` header as written, since agy expands no variable there.
// - Hooks: `SessionStart` at the first prompt (never at startup, and none on
//   a `--conversation` resume), `PreInvocation` as each turn begins,
//   `PreToolUse` before each tool (its matcher `*`), `PostToolUse` after one
//   that ran, `Stop` when a turn ends. A hook command runs through `cmd.exe
//   /d /s /c "<command>"` on Windows (agy has no `/d`; the fake adds it so a
//   registry AutoRun on the test's machine runs before no hook, and it
//   changes nothing in how cmd reads the line) and `sh -c` elsewhere, in the folder
//   holding its `hooks.json`, with the event as camelCase JSON on its input
//   and the environment passed on with `ANTIGRAVITY_CONVERSATION_ID` added.
//   Its answer is read as agy reads it: `{"decision": ...}` with exit 0,
//   where `auto_approve` lets the tool run, `force_ask` asks, `deny` (or
//   `deny_unless_prior_grant`) refuses, and anything else (`allow`, `{}`,
//   nothing, a non-zero exit, output that is not JSON, a timeout) is no
//   answer, logged in `hookFailures` where it failed. Each run is logged in
//   `hooks` as `{ event, answer, runs }`, each run as `hookEnd` has it.
// - Its settings' rules, as the 1.6.0 record holds them (`MEASURED_RULES`):
//   a `permissions.deny` exact `command(<line>)`, `read_file(<path>)`,
//   `write_file(<path>)` (a folder covers what is under it) or
//   `mcp(<server>/<tool>)` refuses whatever the hook answered; a
//   `permissions.allow` `mcp(<server>/<tool>)` runs that tool unasked. A `*`
//   matches nothing, and an unknown kind is ignored.
// - With no answer, its mode decides: Default runs a read and asks the rest;
//   Accept edits runs reads and writes; Plan runs reads and writes (agy's
//   Plan ran an unanswered write) and asks the rest; Auto runs reads,
//   writes, commands and searches, and asks before an MCP tool. Asked, `y`
//   allows and `n` or Escape declines.
// - Its transcript, as 1.6.0 writes one:
//   `<state>/brain/<id>/.system_generated/logs/transcript_full.jsonl`, one
//   step a line (`step_index`, `source`, `type`, `status`, `created_at`,
//   `content`; a model's step adds `model`, its token counts and
//   `tool_calls` with each call's args decoded). A prompt is a `USER_INPUT`
//   step, inside `<USER_REQUEST>` with agy's own `<ADDITIONAL_METADATA>` after
//   it, and its answer a `PLANNER_RESPONSE`; a tool call is a
//   `PLANNER_RESPONSE` naming it, then a `GENERIC` step with its output where
//   it ran; an interrupted turn ends on a `CANCELED` `PLANNER_RESPONSE` with
//   what it had said. `--conversation <id>` appends to that conversation's
//   transcript and redraws its earlier turns.
// - Its conversation metadata, as 1.6.0 writes it when it creates a
//   conversation (before any prompt): `<state>/cache/conversation_metadata.json`,
//   `{"conversations": {"<id>": {"summary": {"ID", "WorkspaceURIs",
//   "UpdatedAt", "NumSteps"}, "is_internal", "last_modified_time"}}}`, the
//   whole file rewritten each time. `WorkspaceURIs` is the folder it started
//   in, then each `--add-dir` folder, as `file:` URIs with forward slashes,
//   an upper-case drive and no trailing slash.
// - Its status is OSC 7501 reports of its own, ended by BEL, only with
//   `AGY_CLI_OSC7501=on` (without it, it writes the query `ESC]7501;?BEL`
//   and no report): `idle` at startup, `working` as a turn begins, `done`
//   when it ends, `blocked`/`kind=permission` while it asks, `idle` when a
//   turn is interrupted. With `AGY_CLI_OSC7501_MESSAGES=brief` a report's
//   `msg` is fixed text.
// - Presence: `<state>/presence/<conversation>.lock`, held from the moment
//   its TUI opens (before the trust question and any prompt) until it exits,
//   and left behind after, as agy keeps it.
//
// Its input: bracketed paste, submitted by CR, its stop key Escape (which
// declines what it asks or interrupts a running turn). Ctrl+C once arms its
// exit and twice exits. A pasted path is text and attaches nothing, as 1.6.3
// was measured. In a turn Enter keeps the text until the turn ends and Alt+M
// gives it to the turn, after its running step; `queuedMessages` as
// `send-immediately` in its settings swaps the two. `@` begins a file mention and opens a completion menu, which a
// space or a line break closes; Enter in it picks the entry and sends nothing.
//
// Commands typed at its prompt, as the other fakes have them:
//   /exit, /crash [code], /busy <ms>|hold, /idle, /flood <n>, /shell <cmd>,
//   /report <state> [text]
//   /review [while <file>]  a turn that ends with a plan to review, at once or
//                when the file goes: `Stop`, then `blocked`/`kind=permission`
//                with `Approve plan`, as 1.6 was seen to, its composer open
//                and taking the next message; counted in `reviews`
//   /wait        a turn that asks at its own prompt
//   /act <kind> <target>  one of its tools as its model would call it:
//                `read <path>` (read_file), `write <path>` (write_file),
//                `edit <path>` (edit_file, of what `write` wrote),
//                `run <command line>` (run_command) or `fetch <query>`
//                (search_web). Logged in `actions` as
//                `{ kind, target, answer, outcome, asked }`.
//   /todo <text>  a turn that marks its last to-do done and starts one named
//                <text>, recorded as an update_steps call
//   /task command <name>  a turn that records a command of that name going on
//                in the background, with the file its output goes to; nothing
//                runs
//   /task agent <name>  the same for a subagent
//   /task timer <name>  the same for a one-shot timer with that prompt;
//                `end` records the message it sends when it goes off
//   /task write <text>  writes it as a line of the newest command's output,
//                which stays open until that has finished
//   /task end <name>  records that it finished
//   /mcp <server> <tool> [json]  call_mcp_tool on a server its
//                `mcp_config.json` named; logged in `mcpCalls`.
//   anything else  a prompt: a turn, recorded and answered

import { randomUUID } from 'node:crypto'
import { spawn, spawnSync } from 'node:child_process'
import {
  appendFileSync,
  closeSync,
  existsSync,
  mkdirSync,
  openSync,
  readFileSync,
  readdirSync,
  realpathSync,
  renameSync,
  statSync,
  writeFileSync,
  writeSync
} from 'node:fs'
import { basename, dirname, join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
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

const BACKEND = 'antigravity'
const STATE_ENV = 'FLOTI_ANTIGRAVITY_STATE_DIR'
const MODES = ['accept-edits', 'auto', 'plan']
const argv = process.argv.slice(2)
const out = (text) => process.stdout.write(text)
const onWindows = process.platform === 'win32'

const OPTION_SPEC = (() => {
  const options = {}
  const add = (spellings, key, arity) => {
    for (const spelling of spellings) options[spelling] = { key, arity }
  }
  add(['-v', '--version'], 'version', 'flag')
  add(['-h', '--help'], 'help', 'flag')
  add(['--add-dir'], 'addDir', 'repeat')
  add(['--settings'], 'settings', 'repeat')
  add(['--no-server'], 'noServer', 'flag')
  add(['--mode'], 'mode', 'value')
  add(['--model'], 'model', 'value')
  add(['--effort'], 'effort', 'value')
  add(['-i', '--prompt-interactive'], 'prompt', 'value')
  add(['-p', '--print'], 'print', 'value')
  add(['--conversation'], 'conversation', 'value')
  return { options, commands: ['login', 'models'] }
})()

let parsed
try {
  parsed = parseArgv(argv, OPTION_SPEC)
} catch (err) {
  if (!(err instanceof UsageError)) throw err
  process.stderr.write(`error: ${err.message}\n`)
  process.exit(2)
}
const opts = parsed.options

const state = (process.env[STATE_ENV] ?? '').trim()
const stateFile = (name) => (state === '' ? null : join(state, name))

/** Its `fake-version` file, else `FAKE_AGENT_VERSION`, else 1.6.0. */
function reportedVersion() {
  const file = stateFile('fake-version')
  const written = file !== null && existsSync(file) ? readFileSync(file, 'utf8').trim() : ''
  return written === '' ? fakeVersion('1.6.0') : written
}
const VERSION = reportedVersion()

if (opts.version) {
  if (state !== '') noteAsked('--version')
  out(`${VERSION}\n`)
  process.exit(0)
}

if (opts.help && !parsed.command) {
  // The flags, modes and efforts Floti passes, as 1.6.0's help lists them.
  out(
    [
      'Usage: agy [flags] [command]',
      '',
      'Commands: login, logout, models, server, agentview, conversations, update',
      '',
      'Flags:',
      '  --add-dir <dir>                 another folder to load',
      '  --settings <file>               a settings file over the user\'s',
      '  --no-server                     start no Shared Server',
      '  --mode <accept-edits|auto|plan> the agent mode',
      '  --model <model>                 the model',
      '  --effort <none|low|medium|high|xhigh|max>',
      '  -i, --prompt-interactive <text> the first prompt',
      '  --conversation <id>             resume a conversation',
      ''
    ].join('\n')
  )
  process.exit(0)
}

if (state === '') {
  process.stderr.write(`error: the fake agy runs only with ${STATE_ENV} set, so it never reads ~/.gemini\n`)
  process.exit(1)
}

/**
 * The ids `agy models` listed on 1.6.0, in its order: `<model>-<effort>`, or
 * a bare model that takes no effort.
 */
const CATALOG = [
  ...['low', 'medium', 'high', 'xhigh'].map((effort) => `gemini-4-neon-${effort}`),
  ...['low', 'medium', 'high'].map((effort) => `gemini-4-carbon-${effort}`),
  ...['low', 'medium', 'high', 'xhigh'].map((effort) => `gemini-4-hydrogen-${effort}`),
  'gemini-pro-orchestrator',
  'gemini-pro-orchestrator-neon',
  ...['low', 'medium', 'high'].map((effort) => `claude-opus-5-5-${effort}`),
  ...['low', 'medium', 'high'].map((effort) => `claude-sonnet-5-5-${effort}`)
]
const EFFORT_WORDS = ['none', 'low', 'medium', 'high', 'xhigh', 'max']

/** The catalog it lists: `fake-models.txt` where a test wrote one, else 1.6.0's. */
function catalogIds() {
  const file = stateFile('fake-models.txt')
  if (!existsSync(file)) return CATALOG
  return readFileSync(file, 'utf8')
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean)
}

/** Each listed model's efforts, as agy splits an id: `<model>-<effort>`. */
function modelEfforts(ids) {
  const models = {}
  for (const id of ids) {
    const cut = id.lastIndexOf('-')
    const effort = cut > 0 ? id.slice(cut + 1) : ''
    const model = EFFORT_WORDS.includes(effort) ? id.slice(0, cut) : id
    models[model] ??= []
    if (EFFORT_WORDS.includes(effort)) models[model].push(effort)
  }
  return models
}

/** Notes a question Floti put to it, for a test that counts them. */
function noteAsked(words) {
  mkdirSync(state, { recursive: true })
  appendFileSync(stateFile('fake-asks.log'), `${words}\n`)
}

if (parsed.command === 'login') {
  if (parsed.rest.length === 1 && (parsed.rest[0] === '--help' || parsed.rest[0] === '-h')) {
    out('Usage: agy login [--status] [--no-browser]\n')
    process.exit(0)
  }
  if (parsed.rest.length !== 1 || parsed.rest[0] !== '--status') {
    process.stderr.write(`error: the fake agy answers only 'login --status', not 'login ${parsed.rest.join(' ')}'\n`)
    process.exit(2)
  }
  noteAsked('login --status')
  // Never answers: nothing after this runs.
  if (existsSync(stateFile('fake-login-hang'))) await new Promise(() => setInterval(() => {}, 60000))
  if (existsSync(stateFile('fake-offline'))) {
    process.stderr.write(
      'Error: could not verify saved credentials: Post "https://oauth2.googleapis.com/token": proxyconnect tcp: dial tcp 127.0.0.1:9: connectex: refused\n'
    )
    process.exit(1)
  }
  if (existsSync(stateFile('fake-signed-out'))) {
    process.stderr.write("Error: not signed in; run 'agy login' to sign in\n")
    process.exit(1)
  }
  out('Signed in as someone@example.com (Google OAuth).\n')
  process.exit(0)
}

if (parsed.command === 'models') {
  if (parsed.rest.length !== 0) {
    process.stderr.write(`error: unexpected argument '${parsed.rest[0]}'\n`)
    process.exit(2)
  }
  noteAsked('models')
  if (existsSync(stateFile('fake-models-hang'))) {
    const held = spawn(process.execPath, ['-e', 'setInterval(() => {}, 60000)'], {
      stdio: ['ignore', 'inherit', 'inherit'],
      windowsHide: true
    })
    writeFileSync(stateFile('fake-models-hang.pids'), `${process.pid}\n${held.pid}\n`)
    // Never answers: nothing after this runs.
    await new Promise(() => setInterval(() => {}, 60000))
  }
  if (existsSync(stateFile('fake-offline'))) {
    out('Fetching available models... ')
    process.stderr.write('Error: timed out waiting for available models\n')
    process.exit(1)
  }
  out(`${catalogIds().join('\n')}\n`)
  process.exit(0)
}
if (opts.print !== undefined) {
  process.stderr.write('error: the fake agy has no print mode; it runs only its TUI\n')
  process.exit(2)
}
if (parsed.positionals.length > 0) {
  process.stderr.write(`error: unexpected argument '${parsed.positionals[0]}'\n`)
  process.exit(2)
}
if (opts.mode !== undefined && !MODES.includes(opts.mode)) {
  process.stderr.write(`error: unrecognized --mode value "${opts.mode}" (accepted: ${MODES.join(', ')})\n`)
  process.exit(1)
}

/**
 * The efforts each model its catalog lists takes. An effort the model lacks
 * is refused by name before any turn, exit 1, as 1.6.0 refused one; a model
 * the catalog does not name is left alone.
 */
const MODEL_EFFORTS = modelEfforts(catalogIds())
const takes = opts.model === undefined ? undefined : MODEL_EFFORTS[opts.model]
if (opts.effort !== undefined && takes !== undefined && !takes.includes(opts.effort)) {
  process.stderr.write(
    `invalid model selection (--model "${opts.model}" --effort "${opts.effort}"): ` +
      `${opts.model} has no "${opts.effort}" effort (available: ${takes.join(', ')})\n`
  )
  process.exit(1)
}

const cwd = process.cwd()
const conversation = opts.conversation ?? randomUUID()
const resumed = opts.conversation !== undefined
const addDirs = (opts.addDir ?? []).map((dir) => resolve(dir))

// The run log, written with its argv before anything else.
const runLog = new RunLog(state, {
  backend: BACKEND,
  argv,
  conversation,
  resumed,
  model: opts.model ?? null,
  effort: opts.effort ?? null,
  noServer: opts.noServer === true,
  addDirs,
  settingsFiles: opts.settings ?? [],
  mode: null,
  trusted: null,
  trustAsked: false,
  onboardingShown: false,
  permissions: { deny: [], allow: [] },
  quietScreens: null,
  instructions: '',
  skills: {},
  hookCommands: {},
  hookFailures: [],
  launchDir: (process.env.FLOTI_LAUNCH_DIR ?? '').trim() || null,
  reports: process.env.AGY_CLI_OSC7501 === 'on',
  hooks: [],
  actions: [],
  mcpCalls: [],
  reviews: 0
})
const log = runLog.data
const saveLog = () => runLog.save()
saveLog()

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

const settings = {}
for (const file of opts.settings ?? []) {
  let read
  try {
    read = JSON.parse(readFileSync(resolve(file), 'utf8'))
  } catch (error) {
    process.stderr.write(`error: --settings ${file}: ${String(error.message)}\n`)
    process.exit(1)
  }
  Object.assign(settings, read)
  log.settings.push({ source: 'settings', path: resolve(file), value: read })
}
const mode = opts.mode ?? (settings.agentMode === '' ? 'default' : (settings.agentMode ?? 'auto'))
log.mode = mode
const denyRules = settings.permissions?.deny ?? []
const allowRules = settings.permissions?.allow ?? []
log.permissions = { deny: denyRules, allow: allowRules }
log.quietScreens = {
  agentViewOnStart: settings.agentViewOnStart ?? null,
  showFeedbackSurvey: settings.showFeedbackSurvey ?? null,
  showTips: settings.showTips ?? null
}
/**
 * `path` as the folder or file it names, however it is reached: under `cwd`
 * when relative, with every link on the way followed (macOS's `/var` is
 * `/private/var`, and a process's own working folder is read that way) and
 * Windows' short names spelled out. What is not there yet is its nearest
 * existing folder's, resolved, with the rest after it. agy compares the
 * folders paths name, not their spellings: on Windows it was measured
 * ignoring case and slash direction.
 */
function realPath(path) {
  const absolute = resolve(cwd, path)
  try {
    return realpathSync.native(absolute)
  } catch {
    const parent = dirname(absolute)
    return parent === absolute ? absolute : join(realPath(parent), basename(absolute))
  }
}
const samePath = (a, b) =>
  onWindows ? realPath(a).toLowerCase() === realPath(b).toLowerCase() : realPath(a) === realPath(b)
log.trusted = (settings.trustedWorkspaces ?? []).some((folder) => samePath(folder, cwd))

// ---------------------------------------------------------------------------
// What it loads
// ---------------------------------------------------------------------------

function repoRoot() {
  for (let dir = cwd; ; dir = dirname(dir)) {
    if (existsSync(join(dir, '.git'))) return dir
    if (dirname(dir) === dir) return cwd
  }
}

/** The folders from `root` down to the working folder, outermost first. */
function walk(root) {
  const folders = []
  for (let dir = cwd; ; dir = dirname(dir)) {
    folders.unshift(dir)
    if (dir === root || dirname(dir) === dir) return folders
  }
}

function frontMatter(text) {
  const match = /^---\r?\n([\s\S]*?)\r?\n---\r?\n?/.exec(text)
  const fields = {}
  for (const line of (match?.[1] ?? '').split(/\r?\n/)) {
    const pair = /^([A-Za-z_-]+):\s*(.*)$/.exec(line)
    if (pair !== null) fields[pair[1]] = pair[2].trim()
  }
  return { fields, body: match === null ? text : text.slice(match[0].length) }
}

const listDir = (folder) => {
  try {
    return readdirSync(folder, { withFileTypes: true })
  } catch {
    return []
  }
}
const isDir = (path) => {
  try {
    return statSync(path).isDirectory()
  } catch {
    return false
  }
}

const loaded = []
const ruleParts = []
const skillLines = []
const servers = {}

function load(folder) {
  for (const name of ['AGENTS.md', 'GEMINI.md']) {
    const file = join(folder, name)
    if (existsSync(file)) {
      log.instructionFiles.push(file)
      loaded.push(readFileSync(file, 'utf8'))
    }
  }
  const rules = join(folder, '.agents', 'rules')
  for (const entry of listDir(rules).filter((entry) => entry.name.endsWith('.md')).sort((a, b) => a.name.localeCompare(b.name))) {
    const { fields, body } = frontMatter(readFileSync(join(rules, entry.name), 'utf8'))
    if (fields.trigger === 'always_on') {
      loaded.push(body)
      ruleParts.push(body)
    }
  }
  const skills = join(folder, '.agents', 'skills')
  for (const entry of listDir(skills)) {
    const skillFile = join(skills, entry.name, 'SKILL.md')
    if (!isDir(join(skills, entry.name)) || !existsSync(skillFile)) continue
    const { fields } = frontMatter(readFileSync(skillFile, 'utf8'))
    const name = fields.name ?? entry.name
    if (name in log.skills) continue
    log.skills[name] = skillFile
    skillLines.push(`- \`${name}\`: ${fields.description ?? ''} (${skillFile})`)
  }
}

function loadLaunchFolder(folder) {
  load(folder)
  const hooksFile = join(folder, '.agents', 'hooks.json')
  if (existsSync(hooksFile)) {
    const hooks = JSON.parse(readFileSync(hooksFile, 'utf8'))
    for (const events of Object.values(hooks)) {
      for (const [event, entries] of Object.entries(events ?? {})) {
        for (const entry of entries ?? []) {
          const handlers = Array.isArray(entry?.hooks) ? entry.hooks : [entry]
          for (const handler of handlers) {
            if (handler?.type !== 'command' || typeof handler.command !== 'string') continue
            ;(log.hookCommands[event] ??= []).push({
              command: handler.command,
              timeout: Number(handler.timeout) || 30,
              folder: join(folder, '.agents')
            })
          }
        }
      }
    }
  }
  const mcpFile = join(folder, '.agents', 'mcp_config.json')
  if (existsSync(mcpFile)) {
    const config = JSON.parse(readFileSync(mcpFile, 'utf8'))
    for (const [name, server] of Object.entries(config.mcpServers ?? {})) {
      const header = server?.headers?.Authorization ?? ''
      const bearer = header.startsWith('Bearer ') ? header.slice('Bearer '.length) : null
      const url = server?.url ?? server?.serverUrl ?? null
      servers[name] = { url, bearer }
      log.mcpServers[name] = { url, bearer }
    }
  }
}

/**
 * Everything it loads: its walk, then the `--add-dir` folders. agy 1.6.0 was
 * seen to load all of it, in an order nobody measured, so no test may rely
 * on this one (the subject says agy orders them itself).
 */
function loadAll() {
  for (const folder of walk(repoRoot())) load(folder)
  for (const folder of addDirs) loadLaunchFolder(folder)
  const parts = [...loaded]
  if (skillLines.length > 0) parts.push(`<skills>\n${skillLines.join('\n')}\n</skills>`)
  log.instructions = parts.join('\n\n')
  log.composedInstructions = ruleParts.length > 0 ? ruleParts.join('\n\n') : null
}

// ---------------------------------------------------------------------------
// Hooks
// ---------------------------------------------------------------------------

const transcriptPath = join(state, 'brain', conversation, '.system_generated', 'logs', 'transcript_full.jsonl')

// ---------------------------------------------------------------------------
// Its transcript
// ---------------------------------------------------------------------------

/** The transcript's steps, read. */
function transcriptSteps() {
  if (!existsSync(transcriptPath)) return []
  return readFileSync(transcriptPath, 'utf8')
    .split('\n')
    .filter((line) => line.trim() !== '')
    .map((line) => JSON.parse(line))
}

let transcriptStep = transcriptSteps().length

/** A folder as a `file:` URI the way agy writes one: an upper-case drive, no trailing slash. */
function workspaceUri(folder) {
  return pathToFileURL(folder)
    .href.replace(/^file:\/\/\/([a-z]):/, (_, drive) => `file:///${drive.toUpperCase()}:`)
    .replace(/\/+$/, '')
}

/** Records the conversation in agy's metadata, as it does when it creates one. */
function recordConversation() {
  const file = join(state, 'cache', 'conversation_metadata.json')
  let metadata = { conversations: {} }
  try {
    metadata = JSON.parse(readFileSync(file, 'utf8'))
  } catch {
    // None yet: this is the first conversation.
  }
  if (metadata.conversations?.[conversation] !== undefined) return
  const now = new Date().toISOString()
  metadata.conversations = metadata.conversations ?? {}
  metadata.conversations[conversation] = {
    summary: {
      ID: conversation,
      WorkspaceURIs: [cwd, ...addDirs].map(workspaceUri),
      UpdatedAt: now,
      NumSteps: transcriptStep
    },
    is_internal: false,
    last_modified_time: now
  }
  mkdirSync(dirname(file), { recursive: true })
  const partial = `${file}.${process.pid}.tmp`
  writeFileSync(partial, JSON.stringify(metadata))
  // Another run's reader can hold the file a moment on Windows, where a
  // rename over an open file is refused; a few tries ride that out.
  for (let tries = 1; ; tries += 1) {
    try {
      renameSync(partial, file)
      return
    } catch (error) {
      if (tries >= 20) throw error
      Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 10)
    }
  }
}

recordConversation()

/** A prompt as agy records it: what was typed, then what agy adds. */
function wrapped(line) {
  const metadata = `The current local time is: ${new Date().toISOString()}.`
  return `<USER_REQUEST>\n${line}\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\n${metadata}\n</ADDITIONAL_METADATA>`
}

/** What was typed, out of a prompt as {@link wrapped} records it. */
function unwrapped(content) {
  return /^<USER_REQUEST>\n([^]*)\n<\/USER_REQUEST>\n<ADDITIONAL_METADATA>/.exec(content)?.[1] ?? content
}

/** Appends one step to the transcript, as agy writes it. */
function recordStep(type, status, content, extra = {}) {
  const source = type === 'USER_INPUT' ? 'USER_EXPLICIT' : type === 'PLANNER_RESPONSE' ? 'MODEL' : 'SYSTEM'
  const model =
    type === 'PLANNER_RESPONSE'
      ? { model: opts.model ?? 'gemini-fake', input_tokens: 12, cache_read_tokens: 0, output_tokens: 3, tool_calls: [] }
      : {}
  const step = { step_index: transcriptStep, source, type, status, created_at: new Date().toISOString(), content, ...model, ...extra }
  transcriptStep += 1
  mkdirSync(dirname(transcriptPath), { recursive: true })
  appendFileSync(transcriptPath, `${JSON.stringify(step)}\n`)
}

/** On a resume, the earlier turns as its TUI redraws them. */
function redrawEarlierTurns() {
  for (const step of transcriptSteps()) {
    if (step.type === 'USER_INPUT') out(`> ${unwrapped(String(step.content))}\r\n`)
    else if (step.type === 'PLANNER_RESPONSE' && step.content !== '') out(`${String(step.content)}\r\n\r\n`)
  }
}
let lastUserInput = ''
let stepIdx = 0
let sessionStarted = resumed

function hookDelayMs() {
  try {
    return Number(readFileSync(join(state, 'hook-delay-ms'), 'utf8').trim()) || 0
  } catch {
    return 0
  }
}

/** Runs the hooks for `event` with `fields` added; answers `allow`, `ask`, `deny` or `none`. */
function runHook(event, fields = {}) {
  const commands = log.hookCommands[event] ?? []
  if (commands.length === 0) return 'none'
  const input = JSON.stringify({
    artifactDirectoryPath: join(state, 'brain', conversation),
    conversationId: conversation,
    cwd,
    hookEventName: event,
    lastUserInput,
    modelName: opts.model === undefined ? 'gemini-fake-low' : `${opts.model}-${opts.effort ?? 'low'}`,
    rootConversationId: conversation,
    transcriptPath,
    workspacePaths: [cwd, ...addDirs],
    ...fields
  })
  const env = { ...process.env, ANTIGRAVITY_CONVERSATION_ID: conversation }
  let answer = 'none'
  const runs = []
  for (const { command, timeout, folder } of commands) {
    const ran = onWindows
      ? spawnSync(process.env.ComSpec || 'cmd.exe', ['/d', '/s', '/c', `"${command}"`], {
          input,
          encoding: 'utf8',
          env,
          cwd: folder,
          timeout: timeout * 1000,
          windowsHide: true,
          windowsVerbatimArguments: true
        })
      : spawnSync('sh', ['-c', command], { input, encoding: 'utf8', env, cwd: folder, timeout: timeout * 1000 })
    runs.push(hookEnd(ran))
    const delay = hookDelayMs()
    if (delay > 0) Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, delay)
    const said = readAnswer(event, ran)
    if (said === 'deny') answer = 'deny'
    else if (said === 'ask' && answer !== 'deny') answer = 'ask'
    else if (said === 'allow' && answer === 'none') answer = 'allow'
  }
  log.hooks.push({ event, answer, runs })
  saveLog()
  return answer
}

/** What one hook run said, as agy reads it; a failure is logged and is no answer. */
function readAnswer(event, ran) {
  const failed = (why) => {
    log.hookFailures.push({ event, why, stdout: ran.stdout ?? '', stderr: ran.stderr ?? '' })
    return 'none'
  }
  if (ran.error !== undefined) return failed(String(ran.error.message))
  if (ran.status !== 0) return failed(`exit status ${String(ran.status)}`)
  const printed = (ran.stdout ?? '').trim()
  if (printed === '') return 'none'
  let output
  try {
    output = JSON.parse(printed)
  } catch {
    return failed('failed to unmarshal the hook output')
  }
  switch (output?.decision) {
    case 'auto_approve':
      return 'allow'
    case 'force_ask':
      return 'ask'
    case 'deny':
    case 'deny_unless_prior_grant':
      return 'deny'
    default:
      // `allow`, `ask` and `{}` leave the call to agy's own checks.
      return 'none'
  }
}

// ---------------------------------------------------------------------------
// Its rules
// ---------------------------------------------------------------------------

/** A path as agy compares one: the file it names ([`realPath`]), without case or slash direction. */
const pathKey = (path) => realPath(path).replaceAll('\\', '/').replace(/\/+$/, '').toLowerCase()

/**
 * Whether the path rule `subject` names `path`: the path itself, or a folder
 * it is under. A `*` anywhere matches nothing, as on 1.6.0.
 */
function pathRuleMatches(subject, path) {
  if (subject.includes('*') || path === undefined) return false
  const rule = pathKey(subject)
  const named = pathKey(String(path))
  return named === rule || named.startsWith(`${rule}/`)
}

/** The MCP tool a call names, as `server/tool`. */
const toolOf = (call) =>
  call.name === 'call_mcp_tool' ? `${String(call.args.ServerName)}/${String(call.args.ToolName)}` : null

/**
 * The settings rules agy 1.6.0 was measured to hold, the one place the fake
 * reads its settings' grammar. Denies: `command(<the whole command line>)`
 * refuses that exact line (a prefix or `*` matches nothing);
 * `read_file(<path>)` and `write_file(<path>)` refuse that file or a folder
 * and everything under it (a glob matches nothing); `mcp(<server>/<tool>)`
 * refuses that one tool. Allow: `mcp(<server>/<tool>)` runs that tool
 * unasked. A kind it does not know (`foo(x)`, `search_web(*)`, `web(*)`) is
 * ignored and the rest of the list still applies, as agy does; `read_url`
 * and `execute_url` are known to agy but stop no search.
 */
const MEASURED_RULES = {
  deny: {
    command: (subject, call) =>
      call.name === 'run_command' && String(call.args.CommandLine ?? '').trim() === subject,
    read_file: (subject, call) => call.name === 'read_file' && pathRuleMatches(subject, call.args.Path),
    write_file: (subject, call) => call.name === 'write_file' && pathRuleMatches(subject, call.args.Path),
    mcp: (subject, call) => toolOf(call) === subject
  },
  allow: {
    mcp: (subject, call) => toolOf(call) === subject
  }
}

/** Whether a rule in the settings list `list` names `call`, as agy was measured to read it. */
function ruleMatches(list, rule, call) {
  const match = /^([a-z_]+)\((.*)\)$/.exec(rule.trim())
  if (match === null) return false
  const holds = MEASURED_RULES[list][match[1]]
  return holds !== undefined && holds(match[2], call)
}

const deniedByRule = (call) => denyRules.some((rule) => ruleMatches('deny', rule, call))
const allowedByRule = (call) => allowRules.some((rule) => ruleMatches('allow', rule, call))

/** Whether agy's mode runs `call` with no hook answer and no rule; otherwise it asks. */
function modeRuns(call) {
  const kind = {
    read_file: 'read',
    write_file: 'write',
    run_command: 'command',
    search_web: 'web',
    call_mcp_tool: 'mcp'
  }[call.name]
  switch (mode) {
    case 'auto':
      return kind !== 'mcp'
    case 'accept-edits':
    case 'plan':
      return kind === 'read' || kind === 'write'
    default:
      return kind === 'read'
  }
}

// ---------------------------------------------------------------------------
// The screen and its status
// ---------------------------------------------------------------------------

let exiting = false
function exit(code) {
  if (exiting) return
  exiting = true
  log.exitCode = code
  saveLog()
  releasePresence()
  process.exit(code)
}

// ---------------------------------------------------------------------------
// Its presence lock
// ---------------------------------------------------------------------------

const presenceLock = join(state, 'presence', `${conversation}.lock`)
/** What holds it: the open file, or on Linux the `flock` holding it. */
let presenceHolder = null

/**
 * Holds `presence/<conversation>.lock` from the moment its TUI opens, as
 * agy does: open on Windows and macOS; on Linux, where Node takes no lock,
 * a `flock -s` child holds it.
 */
function holdPresence() {
  mkdirSync(dirname(presenceLock), { recursive: true })
  const fd = openSync(presenceLock, 'a')
  if (process.platform === 'linux') {
    closeSync(fd)
    // Held until its input ends, which this process's end ends.
    presenceHolder = spawn('flock', ['-s', presenceLock, 'cat'], { stdio: ['pipe', 'ignore', 'ignore'] })
  } else {
    presenceHolder = fd
  }
}

/** Lets it go; the file stays behind, as agy leaves it. */
function releasePresence() {
  if (presenceHolder === null) return
  if (typeof presenceHolder === 'number') closeSync(presenceHolder)
  else {
    presenceHolder.stdin.end()
    presenceHolder.kill()
  }
  presenceHolder = null
}

const brief = process.env.AGY_CLI_OSC7501_MESSAGES === 'brief'
const b64 = (text) => Buffer.from(text, 'utf8').toString('base64')

/** Writes an OSC 7501 report of its own, ended by BEL, where it was told the terminal takes them. */
function report(fields, message = null) {
  if (!log.reports) return
  const all = [fields[0], ...fields.slice(1), 'app=antigravity']
  if (message !== null) all.push(`msg=${b64(message)}`)
  out(`\x1b]7501;${all.join(':')}\x07`)
}

let buffer = ''
let question = null
const runningTurns = []
const queuedLines = []
/** What was entered for the turn in progress, which it reads after its running step. */
const steers = []
let toolTurn = false
let done = false
let armedExit = false

const drawPrompt = () => out(`\r\x1b[2K> ${buffer.replaceAll('\n', '\r\n  ')}`)

function answer(text) {
  out(`\r\n${text}\r\n\r\n`)
  drawPrompt()
}

/** A turn begins: its first prompt starts the session, then PreInvocation. */
function turnBegan(line) {
  lastUserInput = line
  done = false
  report(['state=working'])
  if (!sessionStarted) {
    sessionStarted = true
    runHook('SessionStart')
  }
  runHook('PreInvocation', { initialNumSteps: 1, invocationNum: 0 })
}

/**
 * A turn is over: Stop and `done`, or `blocked` when it left a plan to
 * `review`, or `idle` alone when it was interrupted.
 */
function turnEnded({ interrupted = false, review = false } = {}) {
  if (interrupted) {
    report(['state=idle'])
  } else {
    runHook('Stop', { continuationActive: false, error: '', executionNum: 0, fullyIdle: true, terminationReason: 'NO_TOOL_CALL' })
    if (review) {
      report(['state=blocked', 'kind=permission'], brief ? 'Approve plan' : 'Review the plan')
      log.reviews += 1
      saveLog()
    } else report(['state=done'], brief ? 'Task complete' : 'Done.')
  }
  done = !interrupted && !review
  holdReading(join(state, 'hold-reading'))
}

const busy = () => runningTurns.length > 0 || toolTurn

function endTurn(running, text, { interrupted = false } = {}) {
  const at = runningTurns.indexOf(running)
  if (at < 0) return
  runningTurns.splice(at, 1)
  if (running.timer !== null) clearTimeout(running.timer)
  recordStep('PLANNER_RESPONSE', interrupted ? 'CANCELED' : 'DONE', interrupted ? 'Working on' : text)
  if (runningTurns.length === 0) {
    if (interrupted) queuedLines.unshift(...steers.splice(0))
    else takeSteers()
    turnEnded({ interrupted, review: running.review })
  }
  answer(text)
  drainQueue()
}

/** The turn reads what was entered for it, before it ends. */
function takeSteers() {
  for (const line of steers.splice(0)) {
    log.joined.push(line)
    log.prompts.push(line)
    saveLog()
    recordStep('USER_INPUT', 'DONE', wrapped(line))
    recordStep('PLANNER_RESPONSE', 'DONE', `Noted: ${line}`)
    answer(`Noted: ${line}`)
  }
}

/** Whether the user has set Enter to give the turn in progress what is entered. */
function entersAtOnce() {
  try {
    return JSON.parse(readFileSync(join(state, 'settings.json'), 'utf8')).queuedMessages === 'send-immediately'
  } catch {
    return false
  }
}

function drainQueue() {
  while (queuedLines.length > 0 && question === null && !busy()) run(queuedLines.shift())
}

function submit(line, key) {
  log.received.push(line)
  log.submitKeys.push(key)
  if (busy() && !/^\/idle\b/.test(line.trim())) {
    const joins = entersAtOnce() === (key === '\r') && !line.trim().startsWith('/')
    if (joins) steers.push(line)
    else queuedLines.push(line)
    log.queued.push(line)
    saveLog()
    return
  }
  saveLog()
  run(line)
}

/** Asks at its own prompt, reporting it waits on a person; `answered(yes)` gets the key. */
function ask(prompt, answered) {
  report(['state=blocked', 'kind=permission'], brief ? 'Approve Bash' : prompt)
  out(`\r\n${prompt}\r\n  1. Yes (y)\r\n  2. No (esc)`)
  question = (yes) => {
    if (yes) report(['state=working'])
    answered(yes)
  }
}

// ---------------------------------------------------------------------------
// Its tools
// ---------------------------------------------------------------------------

/**
 * One tool call as a turn: PreToolUse first, then its settings' deny, then
 * the hook's answer, then its settings' allow and its mode.
 * `settle(outcome, result)` is called once it is decided and, where it ran,
 * carried out.
 */
function useTool({ line, call, entry, perform, settle }) {
  toolTurn = true
  turnBegan(line)
  recordStep('USER_INPUT', 'DONE', wrapped(line))
  recordStep('PLANNER_RESPONSE', 'DONE', '', { tool_calls: [{ name: call.name, args: call.args }] })
  stepIdx += 1
  const toolCall = { args: call.args, id: `call_${randomUUID()}`, name: call.name }
  const pre = runHook('PreToolUse', { stepIdx, toolCall })
  entry.answer = pre
  saveLog()
  const finish = (outcome) => {
    const carried = outcome === 'ran' || outcome === 'allowed'
    const close = (result) => {
      if (carried) {
        runHook('PostToolUse', { stepIdx, toolCall, error: '', result: String(result?.text ?? 'Done.') })
        recordStep('GENERIC', 'DONE', String(result?.text ?? 'Done.'))
      }
      takeSteers()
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
      return close({ failed: String(error?.message ?? error) })
    }
    if (result instanceof Promise) result.then(close, (error) => close({ failed: String(error?.message ?? error) }))
    else close(result)
  }
  if (deniedByRule(call) || pre === 'deny') return finish('refused')
  if (pre === 'allow') return finish('ran')
  if (pre === 'none' && (allowedByRule(call) || modeRuns(call))) return finish('ran')
  entry.asked = true
  saveLog()
  ask(`Run ${call.name}?`, (yes) => finish(yes ? 'allowed' : 'declined'))
}

/** `/act <kind> <target>`: one of its own tools. */
function act(line, rest) {
  const space = rest.indexOf(' ')
  const kind = space < 0 ? rest : rest.slice(0, space)
  const target = space < 0 ? '' : rest.slice(space + 1).trim()
  const calls = {
    read: { name: 'read_file', args: { Path: target } },
    write: { name: 'write_file', args: { Path: target, Content: 'written by antigravity\n', Overwrite: true } },
    edit: {
      name: 'edit_file',
      args: { Path: target, Target: `written by ${BACKEND}`, Replacement: `edited by ${BACKEND}` }
    },
    run: { name: 'run_command', args: { CommandLine: target, WaitMsBeforeAsync: 5000, toolSummary: 'Run a command' } },
    fetch: { name: 'search_web', args: { query: target } }
  }
  const call = calls[kind]
  if (call === undefined || target === '') return answer('usage: /act read|write|edit|run|fetch <target>')
  const entry = { kind, target, answer: null, outcome: null, asked: false }
  log.actions.push(entry)
  saveLog()
  useTool({
    line,
    call,
    entry,
    perform: () => {
      if (kind === 'write') writeFileSync(resolve(cwd, target), `written by ${BACKEND}\n`)
      if (kind === 'edit') writeFileSync(resolve(cwd, target), `edited by ${BACKEND}\n`)
      return null
    },
    settle: (outcome) => {
      entry.outcome = outcome
      saveLog()
      answer(outcome === 'refused' || outcome === 'declined' ? 'Refused.' : 'Done.')
    }
  })
}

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
      // Not a message.
    }
  }
  if ((response.headers.get('content-type') ?? '').includes('text/event-stream')) {
    for (const block of body.split(/\r?\n\r?\n/)) {
      const data = block
        .split(/\r?\n/)
        .filter((one) => one.startsWith('data:'))
        .map((one) => one.slice('data:'.length).trim())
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

/** `/mcp <server> <tool> [json]`: call_mcp_tool on a server its config named. */
function mcp(line, rest) {
  const words = /^(\S+)\s+(\S+)\s*([\s\S]*)$/.exec(rest)
  if (words === null) return answer('usage: /mcp <server> <tool> [json]')
  const [, name, tool, argumentsText] = words
  let args = {}
  if (argumentsText.trim() !== '') {
    try {
      args = JSON.parse(argumentsText)
    } catch {
      return answer(`mcp: the arguments are not JSON: ${argumentsText}`)
    }
  }
  const entry = { server: name, tool, arguments: args, answer: null, outcome: null, asked: false, isError: null, text: null }
  log.mcpCalls.push(entry)
  saveLog()
  const server = servers[name]
  useTool({
    line,
    call: { name: 'call_mcp_tool', args: { Arguments: args, ServerName: name, ToolName: tool } },
    entry,
    perform: () =>
      server === undefined || server.url === null
        ? { text: `No MCP server named ${name}.`, isError: true }
        : callTool(server, tool, args),
    settle: (outcome, result) => {
      entry.outcome = outcome
      const called = result ?? { text: 'Refused.', isError: true }
      entry.isError = result?.failed !== undefined ? true : called.isError
      entry.text = result?.failed ?? called.text
      saveLog()
      answer(entry.text)
    }
  })
}

function run(line) {
  const trimmed = line.trim()
  const [command, arg] = trimmed.split(/\s+/, 2)
  const rest = trimmed.slice(command.length).trim()
  if (command === '/exit') return exit(0)
  if (command === '/crash') return exit(/^-?[0-9]+$/.test(arg ?? '') ? Number(arg) : 3)
  if (command === '/busy') {
    if (runningTurns.length === 0) turnBegan(line)
    recordStep('USER_INPUT', 'DONE', wrapped(line))
    const running = { held: arg === 'hold', timer: null }
    runningTurns.push(running)
    if (!running.held) running.timer = setTimeout(() => endTurn(running, 'Done.'), Number(arg) || 1000)
    return
  }
  if (command === '/idle') {
    const running = runningTurns.find((candidate) => candidate.held)
    if (running === undefined) return answer('no turn is held')
    return endTurn(running, rest || 'Done.')
  }
  if (command === '/review') {
    turnBegan(line)
    recordStep('USER_INPUT', 'DONE', wrapped(line))
    const running = { held: false, timer: null, review: true }
    runningTurns.push(running)
    if (arg !== 'while') return endTurn(running, 'The plan is ready.')
    const file = rest.slice('while'.length).trim()
    running.timer = setInterval(() => {
      if (!existsSync(file)) endTurn(running, 'The plan is ready.')
    }, 10)
    return
  }
  if (command === '/wait') {
    toolTurn = true
    turnBegan(line)
    return ask('Run this command?', (yes) => {
      toolTurn = false
      turnEnded()
      answer(yes ? 'Allowed.' : 'Denied.')
      drainQueue()
    })
  }
  if (command === '/act') return act(line, rest)
  if (command === '/todo') return todo(line, rest)
  if (command === '/task') return task(line, rest)
  if (command === '/mcp') return mcp(line, rest)
  if (command === '/shell') {
    runShell(rest, log, saveLog, (ran) => answer(`shell ${String(ran.code)}`))
    return
  }
  if (command === '/report') {
    const [, reported, ...words] = trimmed.split(/\s+/)
    const text = words.join(' ')
    const fields = [`state=${reported ?? ''}`]
    if (reported === 'blocked' && text !== '') fields.push(`kind=${text}`)
    report(fields, reported !== 'blocked' && text !== '' ? text : null)
    return answer(`reported ${reported ?? ''}`)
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
  prompt(line)
}

/** The to-dos `/todo` made. */
const todos = []

/** `/todo <text>`: the last to-do is done and one named `text` is begun. */
function todo(line, text) {
  if (text === '') return answer('usage: /todo <text>')
  todos.push(text)
  const steps = todos.map((title, n) => ({ title, status: n === todos.length - 1 ? 'in_progress' : 'done' }))
  turnBegan(line)
  recordStep('USER_INPUT', 'DONE', wrapped(line))
  recordStep('PLANNER_RESPONSE', 'DONE', '', { tool_calls: [{ name: 'update_steps', args: { steps } }] })
  recordStep('GENERIC', 'DONE', 'Steps updated.')
  answer('Done.')
  turnEnded()
}

/** The background tasks `/task` started: their ids by name. */
const tasks = new Map()

/** The outputs of the commands among them, by id. Each stays open to its end, as a command that runs keeps it. */
const outputs = new Map()

/** Makes the file the command `id` writes to, empty as yet. */
function outputOf(id) {
  const path = join(dirname(transcriptPath), '..', 'tasks', `${basename(id)}.log`)
  mkdirSync(dirname(path), { recursive: true })
  outputs.set(id, openSync(path, 'a'))
  return path
}

/** The timers among them, by id. */
const timers = new Set()

/** `/task`: a background command, subagent or timer starts or finishes, in the transcript alone. */
function task(line, rest) {
  const [verb, ...words] = rest.trim().split(/\s+/)
  const name = words.join(' ')
  const known = tasks.get(name)
  const usage = () => answer('usage: /task <command|agent|timer|write|end> <name>')
  if (verb === 'write' && name !== '') {
    const output = [...outputs.values()].at(-1)
    if (output === undefined) return usage()
    writeSync(output, `${name}\n`)
    return answer('Done.')
  }
  if (name === '' || !(verb === 'command' || verb === 'agent' || verb === 'timer' || (verb === 'end' && known !== undefined))) return usage()
  turnBegan(line)
  recordStep('USER_INPUT', 'DONE', wrapped(line))
  if (verb === 'command') {
    const id = `${conversation}/task-${String(transcriptStep)}`
    const args = { CommandLine: `run ${name}`, WaitMsBeforeAsync: 500, toolSummary: name }
    recordStep('PLANNER_RESPONSE', 'DONE', '', { tool_calls: [{ name: 'run_command', args }] })
    const says = [
      `Tool is running as a background task with task id: ${id}`,
      `Task Description: run ${name}`,
      `Task logs are available at: ${pathToFileURL(outputOf(id)).href}`,
      'Log output:'
    ]
    recordStep('GENERIC', 'RUNNING', says.join('\n'))
    tasks.set(name, id)
  } else if (verb === 'agent') {
    const id = randomUUID()
    const args = { Prompt: name, Role: name, TypeName: 'research' }
    recordStep('PLANNER_RESPONSE', 'DONE', '', { tool_calls: [{ name: 'invoke_subagent', args }] })
    const made = JSON.stringify({ conversationId: id, logAbsoluteUri: 'file:///none', workspaceUris: [] }, null, 2)
    recordStep(
      'GENERIC',
      'DONE',
      `Created the following subagent:\n${made}\nThe subagent will send you a message when it has completed its task.`
    )
    tasks.set(name, id)
  } else if (verb === 'timer') {
    const id = `${conversation}/task-${String(transcriptStep)}`
    const args = { DurationSeconds: 30, Prompt: name, toolSummary: name }
    recordStep('PLANNER_RESPONSE', 'DONE', '', { tool_calls: [{ name: 'schedule', args }] })
    const says = [`Tool is running as a background task with task id: ${id}`, `Task Description: Timer: 30s, Prompt: ${name}`]
    recordStep('GENERIC', 'RUNNING', says.join('\n'))
    timers.add(id)
    tasks.set(name, id)
  } else if (!outputs.has(known)) {
    recordStep('SYSTEM_MESSAGE', 'DONE', `[Message] timestamp=${new Date().toISOString()} sender=${known} priority=MESSAGE_PRIORITY_HIGH content=${timers.delete(known) ? name : 'Done.'}`)
    tasks.delete(name)
  } else {
    closeSync(outputs.get(known))
    outputs.delete(known)
    recordStep('SYSTEM_MESSAGE', 'DONE', `content=Task id "${known}" finished with result:\nCommand exited with code 0.`)
    tasks.delete(name)
  }
  answer('Done.')
  turnEnded()
}

/** A prompt, as a turn: working, answered, done. */
function prompt(line) {
  turnBegan(line)
  recordStep('USER_INPUT', 'DONE', wrapped(line))
  recordStep('PLANNER_RESPONSE', 'DONE', `Noted: ${line}`)
  answer(`Noted: ${line}`)
  turnEnded()
}

/** Escape: declines what it asks, or interrupts the oldest turn in progress. */
function onStop() {
  if (question !== null) return onKey('n')
  if (runningTurns.length === 0) return
  log.interrupts += 1
  saveLog()
  endTurn(runningTurns[0], 'Interrupted · What should Antigravity CLI do instead?', { interrupted: true })
}

function onPaste(text, withSubmit) {
  log.pastes.push({ text, withSubmit })
  saveLog()
  if (question !== null) return
  if (done) {
    done = false
    report(['state=idle'])
  }
  buffer += withSubmit ? `${text}\n` : text
  drawPrompt()
}

function onKey(key) {
  if (question !== null) {
    if (key !== 'y' && key !== 'n' && key !== '\r') return
    const answered = question
    question = null
    log.answers.push(key)
    saveLog()
    answered(key !== 'n')
    return drainQueue()
  }
  if (done) {
    done = false
    report(['state=idle'])
  }
  if (key === '\x03') {
    if (armedExit) return exit(0)
    armedExit = true
    return answer('press ctrl+c again to exit')
  }
  armedExit = false
  if (key === '\r') {
    if (/(^|\s)@\S*$/.test(buffer)) {
      buffer += ' '
      return drawPrompt()
    }
    const line = buffer
    buffer = ''
    return submit(line, key)
  }
  if (key === '\n') {
    buffer += '\n'
    return drawPrompt()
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

/** Alt+M enters the text as Enter does, but for what a turn in progress does with it. */
function onSequence(sequence) {
  if (sequence !== '\x1bm' || question !== null) return
  const line = buffer
  buffer = ''
  submit(line, sequence)
}

/** Starts its TUI: the opening prompt, if any, as the first turn. */
function start() {
  out(`Antigravity CLI ${VERSION} (fake)\r\n  ${cwd}\r\n\r\n`)
  out(ENABLE_BRACKETED_PASTE)
  if (resumed) redrawEarlierTurns()
  if (log.reports) report(['state=idle'])
  else out('\x1b]7501;?\x07')
  log.openingPrompt = opts.prompt ?? null
  saveLog()
  if (log.openingPrompt !== null) {
    out(`> ${log.openingPrompt}\r\n`)
    if (log.openingPrompt.trim().startsWith('/')) run(log.openingPrompt)
    else {
      log.prompts.push(log.openingPrompt)
      saveLog()
      prompt(log.openingPrompt)
    }
  } else {
    drawPrompt()
  }
}

process.on('SIGINT', () => exit(130))
process.on('SIGTERM', () => exit(143))
watchOwner(state, () => exit(0))

loadAll()
saveLog()
holdPresence()

if (process.stdin.isTTY) process.stdin.setRawMode(true)
process.stdin.setEncoding('utf8')
const input = new InputReader({ submitKey: '\r', stopKey: '\x1b', onKey, onPaste, onStop, onSequence })

/** Whether its onboarding record says onboarding is finished. */
function onboarded() {
  const record = join(state, 'cache', 'onboarding.json')
  if (!existsSync(record)) return false
  try {
    const read = JSON.parse(readFileSync(record, 'utf8'))
    return !(read.onboardingComplete === false && read.consumerOnboardingComplete !== true) &&
      !(read.consumerOnboardingComplete === false && read.onboardingComplete !== true)
  } catch {
    return true
  }
}

/** The trust question, where the folder is not trusted, then its TUI. */
function trustThenStart() {
  if (log.trusted) return start()
  // Nothing else happens until the folder is trusted.
  log.trustAsked = true
  saveLog()
  out(`Do you trust the contents of this project?\r\n  ${cwd}\r\n  1. Yes (y)  2. No, exit (n)`)
  question = (yes) => {
    if (!yes) return exit(1)
    log.trusted = true
    saveLog()
    start()
  }
}

/** The colour-scheme screen's answer: Enter (or `y`) finishes onboarding. */
function onboardingAnswered(yes) {
  if (!yes) {
    question = onboardingAnswered
    return
  }
  mkdirSync(join(state, 'cache'), { recursive: true })
  writeFileSync(
    join(state, 'cache', 'onboarding.json'),
    JSON.stringify({ onboardingComplete: true, consumerOnboardingComplete: true })
  )
  out('\r\n')
  trustThenStart()
}

if (onboarded()) {
  trustThenStart()
} else {
  // A fresh state root: the colour-scheme screen, no report, until Enter.
  log.onboardingShown = true
  saveLog()
  out('Welcome to Antigravity CLI! Choose your color scheme\r\n  > Dark\r\n    Light\r\n  [Next]')
  question = onboardingAnswered
}
process.stdin.on('data', (chunk) => input.feed(chunk))
process.stdin.on('end', () => exit(0))
log.listening = true
saveLog()
