// A stand-in for the Codex CLI (`codex`, from npm's `@openai/codex`), shaped as
// 0.174.0 was measured: everything a test can observe of it, deterministically
// and with no network, so the host's tests and `pnpm dev --drive` never run
// the real one.
//
// - It refuses to start without `CODEX_HOME`, so no test can reach the real
//   `~/.codex`. Its run log is `$CODEX_HOME/fake-agent/<pid>.json`, in the
//   shared shape (`common.mjs`).
// - Its rollout, as 0.174.0 writes one:
//   `$CODEX_HOME/sessions/YYYY/MM/DD/rollout-<local start>-<id>.jsonl`, named
//   in its hook events as `transcript_path`, and written only once there is
//   something to keep: a launch given no prompt writes none. Its first line
//   is `session_meta` (id, cwd, timestamp, cli_version); each prompt adds a
//   `turn_context`, the prompt as a `user` message item and as the TUI's
//   `user_message` event (the first prompt preceded by the
//   `<environment_context>` item Codex gives the model), a reasoning summary,
//   and the answer as an `assistant` message item and an `agent_message`
//   event; each tool call adds its call item and its output item. Every line
//   is `{ timestamp, type, payload }`.
// - Its server's record of the thread, as 0.177.3's daemon keeps one: it holds
//   `$CODEX_HOME/thread-writer-locks/<id>.lock` while it runs (open on
//   Windows and macOS; on Linux, where Node takes no lock, `flock -s` holds a
//   shared one for it until its input ends with the fake, so a test can hold
//   it too), and removes the file as it exits, unless `$CODEX_HOME` has a
//   `fake-leaves-lock-files` file, for a test standing in for a server that
//   holds a thread after its TUI ends; ended hard, it leaves the file unheld,
//   as a server that died does. `$CODEX_HOME/state_5.sqlite` open in WAL mode
//   from its start until it ends, and from its first message on its
//   thread's row there
//   (`threads`: id, cwd in Windows' long-path form there, `source` `cli`,
//   `cli_version`, `created_at_ms`), written as the rollout is.
// - `codex resume <id> [options] [prompt]` reopens the conversation whose
//   rollout ends in `<id>`, under the same options (`-C` included): it
//   appends to that rollout, redraws the earlier turns, and reports
//   `SessionStart` with `source: "resume"` and the same id, its
//   `transcript_path` spelled with `\\?\` in front on Windows. An id with no
//   rollout is refused at startup.
// - `--version` (`codex-cli 0.174.0`; a `fake-version` file in `CODEX_HOME`,
//   else `FAKE_AGENT_VERSION`, changes it; while a `fake-version-hang` file
//   is there it never answers) and `--help`, which
//   lists `--approve-for-me` as 0.174.0's does and calls `-c` deprecated as
//   0.177.3's does.
// - `login status`, as 0.174.0 answers it on its standard error: `Logged in
//   using ChatGPT` (exit 0), or `Not logged in` (exit 1) while a
//   `fake-signed-out` file is in `CODEX_HOME`.
// - `debug models`, its catalog as JSON on one line: the models 0.174.0
//   printed on the proof's machine (two listed, three hidden), each cut to
//   the fields Floti reads and a few beside them, or what a
//   `fake-models.json` file in `CODEX_HOME` holds. While a `fake-models-hang`
//   file is there it never answers, and starts a process of its own that
//   holds its output open, as a Codex waiting on its sandbox's setup does;
//   it writes its own pid and that process's to `fake-models-hang.pids`.
//   While a `fake-models-hold` file is there it writes `fake-models-held`
//   and answers once the hold is removed, as a Codex slow to answer does.
// - `-c key=value`, any number: the value is read as TOML, and as a literal
//   string where it is not TOML, as Codex reads it; each is logged in
//   `config` with what it read. It takes `hooks.<Event>`,
//   `mcp_servers.<key>.{url,bearer_token_env_var,tools.<tool>.approval_mode}`,
//   `developer_instructions`, `project_root_markers` and
//   `check_for_update_on_startup`, which it only logs.
//   `approval_policy="untrusted"` is refused at startup.
// - `-a on-request|never`, `-s read-only|workspace-write|danger-full-access`,
//   `--approve-for-me` (its own reviewer approves every escalation),
//   `--dangerously-bypass-approvals-and-sandbox`, `--add-dir <dir>` (more
//   writable folders), `-m <model>` and `-c model_reasoning_effort=<level>`
//   (logged as `model` and `effort`), `-C <dir>`, and the opening prompt as one
//   positional argument, the first turn. Unset, `-a` is `on-request` and `-s`
//   `workspace-write`. `--approve-for-me` with `-a` or `-s` is refused as
//   0.177.3's argument parser refuses it (exit 2): it implies both.
// - `--profile <name>`, once and before a subcommand, is logged. A
//   `model_provider` other than its own needs `model_providers.<id>`, what
//   `-c` says over what its config files do, with a
//   `name`, a `base_url` and an `env_key` whose variable is set; the rollout
//   says which provider a conversation is of, and a resume with another is
//   refused. `model_catalog_json` names a file each of whose models has every
//   field CATALOG_FIELDS lists, or it does not start. A prompt to such a model
//   is put to its provider's `/responses` with the whole conversation and with
//   each server's tools in a `namespace`, and a call it answers with is carried
//   out; each request is logged in `asked` as `{ model, tools, said }`.
// - Hooks given with `-c` run only with `--dangerously-bypass-hook-trust`;
//   without it it logs `hooksUntrusted` and runs none. A hook command runs in
//   Windows PowerShell on Windows (`powershell.exe -NoProfile -Command`) and
//   `sh -c` elsewhere, with the event as JSON on its input, its environment
//   (`FLOTI_LAUNCH_DIR` included) passed on. Answers are read as Codex reads
//   them: before a tool only `permissionDecision: "deny"` counts (or exit 2),
//   and any other answer there is a failed hook, logged in `hookFailures`,
//   after which the call goes ahead; at a permission request
//   `decision.behavior` `allow` or `deny`. Each run is logged in `hooks` as
//   `{ event, answer }`.
// - Its sandbox decides what runs unasked: a read, and a command, run inside
//   any sandbox; a write runs where the sandbox may write (the working folder
//   and each `--add-dir`, under `workspace-write`); a fetch needs the network,
//   which no sandbox gives. Anything else escalates: with `-a never` it is
//   refused; with `--approve-for-me` its reviewer allows it; with `on-request`
//   its PermissionRequest hook runs first, and with no answer it asks at its
//   own prompt (y allows, n or Escape declines). Bypass runs everything its
//   hook does not refuse.
// - An MCP tool runs unasked in Bypass or where `approval_mode = "approve"`
//   marks it; otherwise it is an escalation like any other.
// - Its status is OSC 7501 reports of its own, terminated by ST: `idle` once
//   its composer is up (as 0.178.0 and 0.180.0 were measured), `working` as a
//   turn begins, `done` when it ends (`idle` on the next key),
//   `blocked`/`kind=permission` while it asks, `idle` when a turn is
//   interrupted, `clear` on exit.
// - While a `fake-update-menu` file is in `CODEX_HOME` it opens on its
//   "Update available" menu, whatever `check_for_update_on_startup` says, as
//   0.180.0 draws it when there is a newer Codex. It reports only `blocked`
//   there, under the id `startup/update`, and what it reads is logged in
//   `updateMenu` (null where no menu opened). Enter takes the first choice,
//   to update, which ends it (`updated`); `2` skips it, and it starts.
// - Its SessionStart hook runs as it starts, so a test knows a conversation
//   by it at once; 0.178.0 and 0.180.0 run it only at the first prompt.
// - Its walk: `AGENTS.md` and `.agents/skills` from its project root down to
//   its working folder, the root being the nearest folder at or above it
//   holding one of `project_root_markers` (`.git` unset), else the working
//   folder alone. It logs its instructions as Codex orders them: the
//   developer instructions, then the skills its walk found
//   (`- \`<name>\`: <description> (<path of its SKILL.md>)`), then each
//   `AGENTS.md`, outermost first; the skills it found are in `skills` too.
//
// Its input: bracketed paste, submitted by CR, its stop key Escape (which
// ends a running turn as an interrupt). Enter in a turn steers it: the text
// joins the turn after its running tool call. An LF is a line break in the
// composer. Ctrl-C quits. A paste that is a picture's path alone attaches the
// picture.
//
// Commands typed at its prompt, as the other fake has them:
//   /exit, /crash [code], /busy <ms>|hold, /idle, /flood <n>, /shell <cmd>,
//   /report <state> [text]
//   /busy while <file>  a turn that ends once the file is gone, typed at or
//                not; each turn's end is counted in `turnsEnded`
//   /wait        ask at its own prompt as an escalation does, after its
//                PermissionRequest hook
//   /wait two    the same with two prompts, each asked of the hook first: the
//                newest is drawn, the other as it is answered, and nothing is
//                reported between them
//   /wait unhooked  the same with a prompt no hook runs for, as its prompt for
//                extra permissions is
//   /act <kind> <target>  one of its tools as its model would call it:
//                `read <path>` (a Bash `cat`), `write <path>` (apply_patch
//                adding the file), `edit <path>` (apply_patch updating what
//                `write` wrote), `run <command line>` (Bash) or `fetch <url>`
//                (Bash `curl`, which needs the network). Logged in `actions`
//                as `{ kind, target, answer, outcome, asked }`: `answer` is
//                `deny` from its PreToolUse hook, else what its
//                PermissionRequest hook answered, else `none`; `outcome` is
//                `ran`, `refused`, `allowed` (by a person) or `declined`.
//   /todo <text>  a turn that marks its last to-do done and starts one named
//                <text>, recorded as an update_plan call
//   /task command <name>  a turn that runs the command line <name> in a script
//                that goes on in the background
//   /task end <name>  waits for it, and records that it ended
//   /mcp <server> <tool> [json]  a tool of a server its config named, by the
//                Floti name (`floti-browser`, its key `floti_browser`) or the
//                key; logged in `mcpCalls`.
//   anything else  a prompt: a turn, recorded and answered

import { spawn, spawnSync } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import {
  appendFileSync,
  closeSync,
  existsSync,
  mkdirSync,
  openSync,
  readFileSync,
  readdirSync,
  rmSync,
  writeFileSync
} from 'node:fs'
import { dirname, isAbsolute, join, relative, resolve } from 'node:path'
import {
  ENABLE_BRACKETED_PASTE,
  fakeVersion,
  holdReading,
  holdWhile,
  hookEnd,
  InputReader,
  parseArgv,
  PastedPictures,
  RunLog,
  runShell,
  UsageError,
  watchOwner
} from './common.mjs'

const BACKEND = 'codex'
const argv = process.argv.slice(2)
const out = (text) => process.stdout.write(text)
const onWindows = process.platform === 'win32'

const OPTION_SPEC = (() => {
  const options = {}
  const add = (spellings, key, arity) => {
    for (const spelling of spellings) options[spelling] = { key, arity }
  }
  add(['-V', '--version'], 'version', 'flag')
  add(['-h', '--help'], 'help', 'flag')
  add(['-c', '--config'], 'config', 'repeat')
  add(['-a', '--ask-for-approval'], 'approval', 'value')
  add(['-s', '--sandbox'], 'sandbox', 'value')
  add(['--approve-for-me'], 'approveForMe', 'flag')
  add(['--dangerously-bypass-approvals-and-sandbox', '--yolo'], 'bypass', 'flag')
  add(['--dangerously-bypass-hook-trust'], 'hookTrust', 'flag')
  add(['--add-dir'], 'addDir', 'repeat')
  add(['-m', '--model'], 'model', 'value')
  add(['-C', '--cd'], 'cd', 'value')
  add(['--profile'], 'profile', 'value')
  return { options, commands: ['exec', 'resume', 'login', 'logout', 'mcp', 'debug', 'sandbox', 'apply', 'fork'] }
})()

// A profile stands before a subcommand, which is otherwise the first word.
const profile = argv[0] === '--profile' ? (argv[1] ?? null) : null
let parsed
try {
  parsed = parseArgv(profile === null ? argv : argv.slice(2), OPTION_SPEC)
} catch (err) {
  if (!(err instanceof UsageError)) throw err
  process.stderr.write(`error: ${err.message}\n`)
  process.exit(2)
}
// `codex resume <id> [options] [prompt]`: the same options, after the
// conversation it reopens.
let resumeId = null
if (parsed.command === 'resume') {
  try {
    parsed = parseArgv(parsed.rest, { options: OPTION_SPEC.options, commands: [] })
  } catch (err) {
    if (!(err instanceof UsageError)) throw err
    process.stderr.write(`error: ${err.message}\n`)
    process.exit(2)
  }
  resumeId = parsed.positionals.shift() ?? null
  if (resumeId === null) {
    process.stderr.write('error: the fake codex resumes a conversation named by its id\n')
    process.exit(2)
  }
}
const opts = parsed.options
if (profile !== null && opts.profile !== undefined) {
  process.stderr.write("error: the argument '--profile <CONFIG_PROFILE>' cannot be used multiple times\n")
  process.exit(2)
}
if (opts.approveForMe === true) {
  const clash = opts.sandbox !== undefined
    ? '--sandbox <SANDBOX_MODE>'
    : opts.approval !== undefined ? '--ask-for-approval <APPROVAL_POLICY>' : null
  if (clash !== null) {
    process.stderr.write(`error: the argument '${clash}' cannot be used with '--approve-for-me'\n`)
    process.exit(2)
  }
}

const home = (process.env.CODEX_HOME ?? '').trim()
const homeFile = (name) => (home === '' ? null : join(home, name))

/**
 * The version it reports: its `fake-version` file, else `FAKE_AGENT_VERSION`,
 * else 0.174.0. The file is its own, so it wins over the variable every fake
 * reads, which a test may set for another agent beside it.
 */
function reportedVersion() {
  const file = homeFile('fake-version')
  const written = file !== null && existsSync(file) ? readFileSync(file, 'utf8').trim() : ''
  return written === '' ? fakeVersion('0.174.0') : written
}
const VERSION = reportedVersion()

if (opts.version) {
  const hang = homeFile('fake-version-hang')
  if (hang !== null && existsSync(hang)) {
    // Never answers, as a Codex busy setting itself up after an update.
    await new Promise(() => setInterval(() => {}, 60000))
  }
  out(`codex-cli ${VERSION}\n`)
  process.exit(0)
}

if (opts.help) {
  out(
    [
      'Codex CLI (fake)',
      '',
      'Usage: codex [OPTIONS] [PROMPT]',
      '',
      'Options:',
      '  -c, --config <key=value>             Deprecated. Override a legacy configuration key.',
      '  -m, --model <MODEL>                  Model the agent should use',
      '  -s, --sandbox <SANDBOX_MODE>         read-only, workspace-write, danger-full-access',
      '  -a, --ask-for-approval <POLICY>      on-request, never',
      '      --approve-for-me                 Route approval requests through automatic review',
      '                                       using the workspace-write sandbox',
      '      --dangerously-bypass-approvals-and-sandbox',
      '      --dangerously-bypass-hook-trust',
      '  -C, --cd <DIR>                       Working root',
      '      --add-dir <DIR>                  More writable directories',
      '  -h, --help                           Print help',
      '  -V, --version                        Print version',
      ''
    ].join('\n')
  )
  process.exit(0)
}

/** Refuses to go on without `CODEX_HOME`, so nothing it does reaches `~/.codex`. */
function requireHome() {
  if (home === '') {
    process.stderr.write('error: the fake codex runs only with CODEX_HOME set, so it never reads ~/.codex\n')
    process.exit(1)
  }
}

// The catalog `codex debug models` printed for 0.174.0, each model cut to the
// fields Floti reads and a few beside them.
const LEVELS = ['low', 'medium', 'high', 'xhigh', 'max']
const catalogModel = (slug, displayName, visibility, priority, levels = LEVELS) => ({
  slug,
  display_name: displayName,
  description: `${displayName} (fake)`,
  default_reasoning_level: 'medium',
  supported_reasoning_levels: levels.map((effort) => ({ effort, description: `${effort} reasoning` })),
  shell_type: 'unified_exec',
  visibility,
  supported_in_api: true,
  priority
})
const CATALOG = {
  models: [
    catalogModel('gpt-reserve', 'GPT-Reserve', 'hide', 1),
    catalogModel('gpt-6-luna', 'GPT-6-Luna', 'list', 2),
    catalogModel('gpt-5.6-terra', 'GPT-5.6-Terra', 'hide', 3, [...LEVELS, 'ultra']),
    catalogModel('gpt-5.6-luna', 'GPT-5.6-Luna', 'list', 4),
    catalogModel('codex-auto-review', 'Codex Auto Review', 'hide', 5)
  ]
}

if (parsed.command === 'login' && parsed.rest.length === 1 && parsed.rest[0] === 'status') {
  requireHome()
  if (existsSync(homeFile('fake-signed-out'))) {
    process.stderr.write('Not logged in\n')
    process.exit(1)
  }
  process.stderr.write('Logged in using ChatGPT\n')
  process.exit(0)
}

if (parsed.command === 'debug' && parsed.rest.length === 1 && parsed.rest[0] === 'models') {
  requireHome()
  if (existsSync(homeFile('fake-models-hang'))) {
    const held = spawn(process.execPath, ['-e', 'setInterval(() => {}, 60000)'], {
      stdio: ['ignore', 'inherit', 'inherit'],
      windowsHide: true,
    })
    writeFileSync(homeFile('fake-models-hang.pids'), `${process.pid}\n${held.pid}\n`)
    // Never answers: nothing after this runs.
    await new Promise(() => setInterval(() => {}, 60000))
  } else {
    if (existsSync(homeFile('fake-models-hold'))) {
      writeFileSync(homeFile('fake-models-held'), `${process.pid}\n`)
      await new Promise((done) => {
        const poll = setInterval(() => {
          if (!existsSync(homeFile('fake-models-hold'))) {
            clearInterval(poll)
            done()
          }
        }, 20)
      })
    }
    const file = homeFile('fake-models.json')
    out(existsSync(file) ? `${readFileSync(file, 'utf8').trim()}\n` : `${JSON.stringify(CATALOG)}\n`)
    process.exit(0)
  }
}

if (parsed.command !== null) {
  process.stderr.write(`error: the fake codex has no '${[parsed.command, ...parsed.rest].join(' ')}' subcommand\n`)
  process.exit(2)
}

if (parsed.positionals.length > 1) {
  process.stderr.write(`error: unexpected argument '${parsed.positionals[1]}' found\n`)
  process.exit(2)
}

requireHome()

if (opts.cd !== undefined) process.chdir(resolve(opts.cd))
const cwd = process.cwd()

// ---------------------------------------------------------------------------
// -c values, read as TOML
// ---------------------------------------------------------------------------

class TomlError extends Error {}

/** Reads `text` as one TOML value, all of it, or throws. */
function parseTomlValue(text) {
  let at = 0
  const fail = (what) => {
    throw new TomlError(`${what} at ${String(at)} in ${text}`)
  }
  const space = () => {
    while (at < text.length && (text[at] === ' ' || text[at] === '\t')) at++
  }
  const spaceAndLines = () => {
    while (at < text.length && /[ \t\r\n]/.test(text[at])) at++
  }
  const basic = () => {
    at++
    let value = ''
    for (;;) {
      if (at >= text.length) fail('an unclosed string')
      const char = text[at++]
      if (char === '"') return value
      if (char === '\n') fail('a line break in a string')
      if (char !== '\\') {
        value += char
        continue
      }
      const escape = text[at++]
      const simple = { b: '\b', t: '\t', n: '\n', f: '\f', r: '\r', '"': '"', '\\': '\\', e: '\x1b' }
      if (escape in simple) value += simple[escape]
      else if (escape === 'u' || escape === 'U') {
        const length = escape === 'u' ? 4 : 8
        const hex = text.slice(at, at + length)
        if (!/^[0-9a-fA-F]+$/.test(hex) || hex.length !== length) fail('a bad unicode escape')
        value += String.fromCodePoint(parseInt(hex, 16))
        at += length
      } else fail(`a bad escape \\${String(escape)}`)
    }
  }
  const literal = () => {
    at++
    const end = text.indexOf("'", at)
    if (end < 0) fail('an unclosed literal string')
    const value = text.slice(at, end)
    if (value.includes('\n')) fail('a line break in a literal string')
    at = end + 1
    return value
  }
  const key = () => {
    space()
    if (text[at] === '"') return basic()
    if (text[at] === "'") return literal()
    const match = /^[A-Za-z0-9_-]+/.exec(text.slice(at))
    if (match === null) fail('a key')
    at += match[0].length
    return match[0]
  }
  const value = () => {
    space()
    const char = text[at]
    if (char === '"') return basic()
    if (char === "'") return literal()
    if (char === '[') {
      at++
      const items = []
      spaceAndLines()
      while (text[at] !== ']') {
        items.push(value())
        spaceAndLines()
        if (text[at] === ',') {
          at++
          spaceAndLines()
        } else if (text[at] !== ']') fail('a , or ]')
      }
      at++
      return items
    }
    if (char === '{') {
      at++
      const table = {}
      space()
      if (text[at] === '}') {
        at++
        return table
      }
      for (;;) {
        const path = [key()]
        space()
        while (text[at] === '.') {
          at++
          path.push(key())
          space()
        }
        if (text[at] !== '=') fail('an =')
        at++
        setPath(table, path, value())
        space()
        if (text[at] === ',') {
          at++
          continue
        }
        if (text[at] === '}') {
          at++
          return table
        }
        fail('a , or }')
      }
    }
    const word = /^[A-Za-z0-9_.+:-]+/.exec(text.slice(at))
    if (word === null) fail('a value')
    at += word[0].length
    if (word[0] === 'true') return true
    if (word[0] === 'false') return false
    const number = word[0].replaceAll('_', '')
    if (/^[+-]?[0-9]+$/.test(number)) return Number(number)
    if (/^[+-]?[0-9]+(\.[0-9]+)?([eE][+-]?[0-9]+)?$/.test(number)) return Number(number)
    return fail('a value')
  }
  const read = value()
  space()
  if (at !== text.length) fail('more after the value')
  return read
}

function setPath(table, path, value) {
  let place = table
  for (const part of path.slice(0, -1)) {
    if (typeof place[part] !== 'object' || place[part] === null || Array.isArray(place[part])) place[part] = {}
    place = place[part]
  }
  place[path[path.length - 1]] = value
}

/** Every `-c` override read, as Codex reads it: a value that is not TOML is a string. */
const config = {}
const configLog = []
for (const override of opts.config ?? []) {
  const eq = override.indexOf('=')
  if (eq < 0) {
    process.stderr.write(`error: Invalid override (missing '='): ${override}\n`)
    process.exit(2)
  }
  const key = override.slice(0, eq).trim()
  const text = override.slice(eq + 1)
  let value
  let asToml = true
  try {
    value = parseTomlValue(text.trim())
  } catch (error) {
    if (!(error instanceof TomlError)) throw error
    value = text
    asToml = false
  }
  setPath(config, key.split('.'), value)
  configLog.push({ key, value, asToml })
}

if (config.approval_policy === 'untrusted') {
  process.stderr.write('Error: approval_policy = "untrusted" is no longer supported; remove this setting\n')
  process.exit(1)
}

const refuse = (why) => {
  process.stderr.write(`Error: ${why}\n`)
  process.exit(1)
}

/** What the config file `name` in its home says of the provider `id`: a table's `key = value` lines alone. */
function providerIn(name, id) {
  const file = homeFile(name)
  if (file === null || !existsSync(file)) return {}
  const table = {}
  let isIts = false
  for (const line of readFileSync(file, 'utf8').split(/\r?\n/)) {
    const eq = line.indexOf('=')
    if (line.startsWith('[')) isIts = line.trim() === `[model_providers.${id}]`
    else if (isIts && eq > 0) table[line.slice(0, eq).trim()] = parseTomlValue(line.slice(eq + 1).trim())
  }
  return table
}

/** Its own, which needs no definition. */
const OWN_PROVIDER = 'openai'
const providerId = config.model_provider ?? OWN_PROVIDER
const provider = providerId === OWN_PROVIDER
  ? null
  : {
      ...providerIn('config.toml', providerId),
      ...(profile === null ? {} : providerIn(`${profile}.config.toml`, providerId)),
      ...config.model_providers?.[providerId]
    }
if (provider !== null && Object.keys(provider).length === 0) refuse(`Model provider \`${providerId}\` not found`)
if (provider !== null) {
  for (const field of ['name', 'base_url', 'env_key']) {
    if (typeof provider[field] !== 'string') refuse(`model_providers.${providerId}: missing field \`${field}\``)
  }
  if (!process.env[provider.env_key]) refuse(`Missing environment variable: \`${provider.env_key}\`.`)
}

const CATALOG_FIELDS = [
  'slug',
  'display_name',
  'base_instructions',
  'supported_reasoning_levels',
  'shell_type',
  'visibility',
  'supported_in_api',
  'priority',
  'support_verbosity',
  'truncation_policy',
  'experimental_supported_tools'
]
const catalog = config.model_catalog_json === undefined ? null : JSON.parse(readFileSync(config.model_catalog_json, 'utf8')).models
for (const entry of catalog ?? []) {
  const missing = CATALOG_FIELDS.find((field) => !(field in entry))
  if (missing !== undefined) refuse(`failed to parse model_catalog_json: missing field \`${missing}\``)
}

const bypass = opts.bypass === true
const approval = bypass ? 'never' : (opts.approval ?? config.approval_policy ?? 'on-request')
const sandbox = bypass ? 'danger-full-access' : (opts.sandbox ?? config.sandbox_mode ?? 'workspace-write')
if (!['on-request', 'never'].includes(approval)) {
  process.stderr.write(`error: invalid value '${approval}' for '--ask-for-approval <APPROVAL_POLICY>'\n`)
  process.exit(2)
}
if (!['read-only', 'workspace-write', 'danger-full-access'].includes(sandbox)) {
  process.stderr.write(`error: invalid value '${sandbox}' for '--sandbox <SANDBOX_MODE>'\n`)
  process.exit(2)
}
const writableRoots = [cwd, ...(opts.addDir ?? []).map((dir) => resolve(dir))]

// ---------------------------------------------------------------------------
// The run log and the rollout
// ---------------------------------------------------------------------------

/** The rollout of conversation `id`: a file under a day's folder ending in it. */
function findRollout(id) {
  const sessions = join(home, 'sessions')
  const below = (folder) => {
    try {
      return readdirSync(folder, { withFileTypes: true })
    } catch {
      return []
    }
  }
  for (const year of below(sessions).filter((entry) => entry.isDirectory())) {
    for (const month of below(join(sessions, year.name)).filter((entry) => entry.isDirectory())) {
      for (const dayFolder of below(join(sessions, year.name, month.name)).filter((entry) => entry.isDirectory())) {
        const folder = join(sessions, year.name, month.name, dayFolder.name)
        const file = below(folder).find(
          (entry) => entry.isFile() && entry.name.startsWith('rollout-') && entry.name.toLowerCase().endsWith(`-${id.toLowerCase()}.jsonl`)
        )
        if (file !== undefined) return join(folder, file.name)
      }
    }
  }
  return null
}

const resumedRollout = resumeId === null ? null : findRollout(resumeId)
if (resumeId !== null && resumedRollout === null) {
  process.stderr.write(`Error: no rollout found for thread id ${resumeId}\n`)
  process.exit(1)
}
if (resumedRollout !== null) {
  const was = JSON.parse(readFileSync(resumedRollout, 'utf8').split('\n')[0]).payload.model_provider ?? OWN_PROVIDER
  if (was !== providerId) {
    refuse(`Cannot change this thread's model provider from '${was}' to '${providerId}' on resume. (code -32600)`)
  }
}
const conversation = resumeId === null ? randomUUID() : resumeId.toLowerCase()
const started = new Date()
const pad = (n) => String(n).padStart(2, '0')
const day = [String(started.getFullYear()), pad(started.getMonth() + 1), pad(started.getDate())]
const stamp = `${day.join('-')}T${pad(started.getHours())}-${pad(started.getMinutes())}-${pad(started.getSeconds())}`
const rollout = resumedRollout ?? join(home, 'sessions', ...day, `rollout-${stamp}-${conversation}.jsonl`)
// On a resume the hooks are told the same file in Windows' long-path form.
const transcriptPath = onWindows && resumeId !== null ? `\\\\?\\${rollout}` : rollout
// ---------------------------------------------------------------------------
// Its server's records of the thread
// ---------------------------------------------------------------------------

const threadLock = join(home, 'thread-writer-locks', `${conversation}.lock`)
/** What holds the lock: the open file, or on Linux the `flock` holding it. */
let lockHolder = null

/** Takes the thread's lock for as long as this runs. */
function holdThreadLock() {
  if (home === '') return
  mkdirSync(dirname(threadLock), { recursive: true })
  const fd = openSync(threadLock, 'w')
  if (process.platform === 'linux') {
    closeSync(fd)
    // Its lock is held until its input ends, which this process's end ends.
    lockHolder = spawn('flock', ['-s', threadLock, 'cat'], { stdio: ['pipe', 'ignore', 'ignore'] })
  } else {
    lockHolder = fd
  }
}

/** Lets the thread go: the lock released and its file removed. */
function releaseThreadLock() {
  if (lockHolder === null) return
  if (typeof lockHolder === 'number') closeSync(lockHolder)
  else {
    lockHolder.stdin.end()
    lockHolder.kill()
  }
  lockHolder = null
  if (!existsSync(join(home, 'fake-leaves-lock-files'))) rmSync(threadLock, { force: true })
}

/** The state database while it runs, as Codex keeps it open; null with none. */
let stateDb = null

/**
 * Opens the state database in WAL mode for as long as it runs, its `threads`
 * table made if it is new, as Codex keeps one from its start. Nothing with
 * no `CODEX_HOME`.
 */
function openState() {
  if (home === '') return
  // The module is experimental on Node 22, and its warning would land on the
  // screen.
  const emit = process.emitWarning
  process.emitWarning = (warning, ...rest) => {
    const type = typeof rest[0] === 'string' ? rest[0] : rest[0]?.type
    if (type !== 'ExperimentalWarning') emit.call(process, warning, ...rest)
  }
  let sqlite
  try {
    sqlite = process.getBuiltinModule('node:sqlite')
  } finally {
    process.emitWarning = emit
  }
  const db = new sqlite.DatabaseSync(join(home, 'state_5.sqlite'))
  try {
    db.exec('PRAGMA busy_timeout = 5000')
    db.exec('PRAGMA journal_mode = WAL')
    db.exec(
      'CREATE TABLE IF NOT EXISTS threads (id TEXT PRIMARY KEY, rollout_path TEXT NOT NULL, ' +
        'created_at INTEGER NOT NULL, source TEXT NOT NULL, cwd TEXT NOT NULL, ' +
        "title TEXT NOT NULL DEFAULT '', cli_version TEXT NOT NULL DEFAULT '', created_at_ms INTEGER, name TEXT)"
    )
  } catch (error) {
    db.close()
    throw error
  }
  stateDb = db
}

/** Closes the state database, as Codex does when it ends. */
function closeState() {
  stateDb?.close()
  stateDb = null
}

/** The thread's row in the state database, written once. */
function recordThread() {
  if (stateDb === null) return
  stateDb
    .prepare(
      'INSERT OR IGNORE INTO threads (id, rollout_path, created_at, source, cwd, cli_version, created_at_ms) ' +
        'VALUES (?, ?, ?, ?, ?, ?, ?)'
    )
    .run(
      conversation,
      rollout,
      Math.floor(started.getTime() / 1000),
      'cli',
      onWindows ? `\\\\?\\${cwd}` : cwd,
      VERSION,
      started.getTime()
    )
}

/** Adds one line to the rollout, which starts with `session_meta` when it is first written. */
const appendRollout = (type, payload) => {
  if (!existsSync(rollout)) {
    recordThread()
    mkdirSync(dirname(rollout), { recursive: true })
    const meta = {
      session_id: conversation,
      id: conversation,
      timestamp: started.toISOString(),
      cwd,
      originator: 'codex-tui',
      cli_version: VERSION,
      source: 'cli',
      model_provider: providerId
    }
    appendFileSync(rollout, `${JSON.stringify({ timestamp: new Date().toISOString(), type: 'session_meta', payload: meta })}\n`)
  }
  appendFileSync(rollout, `${JSON.stringify({ timestamp: new Date().toISOString(), type, payload })}\n`)
}
/** The rollout's lines, read. */
const rolloutLines = () => {
  if (!existsSync(rollout)) return []
  return readFileSync(rollout, 'utf8')
    .split('\n')
    .filter((line) => line.trim() !== '')
    .flatMap((line) => {
      try {
        return [JSON.parse(line)]
      } catch {
        return []
      }
    })
}

const runLog = new RunLog(home, {
  backend: BACKEND,
  argv,
  conversation,
  resumed: resumeId !== null,
  model: opts.model ?? null,
  profile: profile ?? opts.profile ?? null,
  provider: providerId,
  catalog,
  asked: [],
  effort: typeof config.model_reasoning_effort === 'string' ? config.model_reasoning_effort : null,
  approval,
  sandbox,
  approveForMe: opts.approveForMe === true,
  bypass,
  hooksTrusted: opts.hookTrust === true,
  hooksUntrusted: [],
  hookFailures: [],
  config: configLog,
  developerInstructions: typeof config.developer_instructions === 'string' ? config.developer_instructions : null,
  projectRootMarkers: null,
  projectRoot: null,
  instructions: '',
  skills: {},
  rollout,
  launchDir: (process.env.FLOTI_LAUNCH_DIR ?? '').trim() || null,
  hooks: [],
  actions: [],
  mcpCalls: [],
  updateMenu: null,
  updated: false,
  turnsEnded: 0
})
const log = runLog.data
const saveLog = () => runLog.save()

// ---------------------------------------------------------------------------
// Its walk: AGENTS.md and .agents/skills from its project root down
// ---------------------------------------------------------------------------

const markers = Array.isArray(config.project_root_markers) ? config.project_root_markers.map(String) : ['.git']
log.projectRootMarkers = markers

function projectRoot() {
  for (let dir = cwd; ; dir = dirname(dir)) {
    if (markers.some((marker) => existsSync(join(dir, marker)))) return dir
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

/** A skill's `name` and `description` from its SKILL.md front matter. */
function frontMatter(text) {
  const match = /^---\r?\n([\s\S]*?)\r?\n---/.exec(text)
  const fields = {}
  for (const line of (match?.[1] ?? '').split(/\r?\n/)) {
    const pair = /^([A-Za-z_-]+):\s*(.*)$/.exec(line)
    if (pair !== null) fields[pair[1]] = pair[2].trim()
  }
  return fields
}

function readWalk() {
  const root = projectRoot()
  log.projectRoot = root
  const agents = []
  const skillLines = []
  for (const folder of walk(root)) {
    const file = join(folder, 'AGENTS.md')
    if (existsSync(file)) agents.push(readFileSync(file, 'utf8'))
    const skills = join(folder, '.agents', 'skills')
    if (!existsSync(skills)) continue
    for (const entry of readdirSync(skills, { withFileTypes: true })) {
      const skillFile = join(skills, entry.name, 'SKILL.md')
      if (!existsSync(skillFile)) continue
      const fields = frontMatter(readFileSync(skillFile, 'utf8'))
      const name = fields.name ?? entry.name
      log.skills[name] = skillFile
      skillLines.push(`- \`${name}\`: ${fields.description ?? ''} (${skillFile})`)
    }
  }
  const parts = []
  if (log.developerInstructions !== null) parts.push(log.developerInstructions)
  if (skillLines.length > 0) parts.push(`<skills_instructions>\n${skillLines.join('\n')}\n</skills_instructions>`)
  for (const text of agents) parts.push(text)
  log.instructions = parts.join('\n\n')
}

// ---------------------------------------------------------------------------
// MCP servers
// ---------------------------------------------------------------------------

/** Each server its config named, by its key: address, token and approved tools. */
const servers = {}

function loadServers() {
  for (const [key, server] of Object.entries(config.mcp_servers ?? {})) {
    const variable = server?.bearer_token_env_var
    const bearer = typeof variable === 'string' ? (process.env[variable] ?? null) : null
    const approved = Object.entries(server?.tools ?? {})
      .filter(([, tool]) => tool?.approval_mode === 'approve')
      .map(([name]) => name)
    servers[key] = { url: server?.url ?? null, bearer, approved }
    log.mcpServers[key] = { url: server?.url ?? null, bearer, approved }
  }
}

// ---------------------------------------------------------------------------
// Hooks
// ---------------------------------------------------------------------------

/** The command lines `-c hooks.<event>` gives for `event`. */
function hookCommands(event) {
  const groups = config.hooks?.[event]
  if (!Array.isArray(groups)) return []
  return groups.flatMap((group) => (Array.isArray(group?.hooks) ? group.hooks : []))
    .filter((hook) => hook?.type === 'command' && typeof hook.command === 'string')
    .map((hook) => hook.command)
}

function hookDelayMs() {
  try {
    return Number(readFileSync(join(home, 'hook-delay-ms'), 'utf8').trim()) || 0
  } catch {
    return 0
  }
}

let turn = null

/**
 * Runs the hooks for `event` with `fields` added to the common ones, and
 * answers what they said as Codex takes it: `deny`, `allow` or `none`.
 */
function runHook(event, fields = {}) {
  const commands = hookCommands(event)
  if (commands.length === 0) return 'none'
  if (!log.hooksTrusted) {
    log.hooksUntrusted.push(event)
    saveLog()
    return 'none'
  }
  const input = JSON.stringify({
    session_id: conversation,
    ...(turn === null ? {} : { turn_id: turn }),
    transcript_path: transcriptPath,
    cwd,
    hook_event_name: event,
    model: opts.model ?? 'gpt-fake',
    permission_mode: 'default',
    ...fields
  })
  let answer = 'none'
  const runs = []
  for (const command of commands) {
    const [program, args] = onWindows
      ? ['powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', command]]
      : ['sh', ['-c', command]]
    const ran = spawnSync(program, args, { input, encoding: 'utf8', env: process.env, windowsHide: true })
    runs.push(hookEnd(ran))
    const delay = hookDelayMs()
    if (delay > 0) Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, delay)
    const said = readAnswer(event, ran)
    if (said === 'deny') answer = 'deny'
    else if (said === 'allow' && answer === 'none') answer = 'allow'
  }
  log.hooks.push({ event, answer, runs })
  saveLog()
  return answer
}

/** What one hook run said, as Codex reads it at `event`; a failure is logged and is no answer. */
function readAnswer(event, ran) {
  const failed = (why) => {
    log.hookFailures.push({ event, why, stdout: ran.stdout ?? '', stderr: ran.stderr ?? '' })
    return 'none'
  }
  if (ran.error !== undefined) return failed(String(ran.error.message))
  if (ran.status === 2) return event === 'PreToolUse' || event === 'PermissionRequest' ? 'deny' : 'none'
  if (ran.status !== 0) return failed(`exit ${String(ran.status)}`)
  const printed = (ran.stdout ?? '').trim()
  if (printed === '') return 'none'
  let output
  try {
    output = JSON.parse(printed)?.hookSpecificOutput
  } catch {
    return failed('not JSON')
  }
  if (event === 'PreToolUse') {
    if (output?.permissionDecision === 'deny') return 'deny'
    return failed(`unsupported permissionDecision ${String(output?.permissionDecision)}`)
  }
  if (event === 'PermissionRequest') {
    const behavior = output?.decision?.behavior
    if (behavior === 'allow' || behavior === 'deny') return behavior
    return failed(`unsupported decision ${String(behavior)}`)
  }
  return 'none'
}

// ---------------------------------------------------------------------------
// The screen and its status
// ---------------------------------------------------------------------------

let exiting = false
function exit(code) {
  if (exiting) return
  exiting = true
  report(['state=clear'], { app: false })
  releaseThreadLock()
  closeState()
  log.exitCode = code
  saveLog()
  process.exit(code)
}

/** Writes an OSC 7501 report of its own, terminated by ST. */
function report(fields, { app = true } = {}) {
  const all = [...fields]
  if (app) all.splice(1, 0, 'app=codex')
  out(`\x1b]7501;${all.join(':')}\x1b\\`)
}

let buffer = ''
/** What y, n or Escape answers at its own prompt, or null while it asks nothing. */
let question = null
const runningTurns = []
const queuedLines = []
/** What was entered for the turn in progress, which it reads after its running step. */
const steers = []
let toolTurn = false
/** Whether its last report was `done`, which the next key turns to `idle`. */
let done = false

const drawPrompt = () => out(`\r\x1b[2K› ${buffer.replaceAll('\n', '\r\n  ')}`)

function answer(text) {
  out(`\r\n${text}\r\n\r\n`)
  drawPrompt()
}

function turnBegan() {
  turn = randomUUID()
  done = false
  report(['state=working'])
}

/** A turn is over: `done`, or `idle` when it was interrupted; then back at its prompt. */
function turnEnded({ interrupted = false } = {}) {
  turn = null
  report([interrupted ? 'state=idle' : 'state=done'])
  done = !interrupted
  log.turnsEnded += 1
  saveLog()
  holdReading(join(home, 'hold-reading'))
}

const busy = () => runningTurns.length > 0 || toolTurn

function endTurn(running, text, { interrupted = false } = {}) {
  const at = runningTurns.indexOf(running)
  if (at < 0) return
  runningTurns.splice(at, 1)
  if (running.timer !== null) clearTimeout(running.timer)
  if (runningTurns.length === 0) {
    if (interrupted) queuedLines.unshift(...steers.splice(0))
    else takeSteers()
    turnEnded({ interrupted })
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
    recordUser(line)
    recordAnswer(`Noted: ${line}`)
    answer(`Noted: ${line}`)
  }
}

function drainQueue() {
  while (queuedLines.length > 0 && question === null && !busy()) run(queuedLines.shift())
}

function submit(line, key) {
  log.received.push(line)
  log.submitKeys.push(key)
  if (busy() && !/^\/idle\b/.test(line.trim())) {
    // Commands of its own wait for the turn's end.
    if (line.trim().startsWith('/')) queuedLines.push(line)
    else steers.push(line)
    log.queued.push(line)
    saveLog()
    return
  }
  saveLog()
  run(line)
}

/** Asks at its own prompt, reporting it waits on a person; `answered(yes)` gets the key. */
function ask(prompt, answered) {
  report(['state=blocked', 'kind=permission'])
  out(`\r\n${prompt}\r\n› 1. Yes, proceed (y)  2. No (esc)`)
  question = (yes) => {
    if (yes) report(['state=working'])
    answered(yes)
  }
}

// ---------------------------------------------------------------------------
// Its tools
// ---------------------------------------------------------------------------

const inside = (path, root) => {
  const rel = relative(root, path)
  return rel === '' || (!rel.startsWith('..') && !isAbsolute(rel))
}

/** Whether `kind` on `target` runs inside its sandbox without escalating. */
function sandboxAllows(kind, target) {
  if (sandbox === 'danger-full-access') return true
  if (kind === 'read' || kind === 'run') return true
  if (kind === 'write') {
    return sandbox === 'workspace-write' && writableRoots.some((root) => inside(resolve(cwd, target), root))
  }
  return false
}

/**
 * One tool call as a turn: PreToolUse decides first; then it runs where it
 * needs no escalation, and otherwise escalates. `settle(outcome, result)`
 * is called once it is decided and, where it ran, carried out.
 */
function useTool({ toolName, toolInput, needsEscalation, entry, perform, settle }) {
  toolTurn = true
  turnBegan()
  holdWhile(join(home, 'hold-tool'))
  const toolUseId = `call-${randomUUID()}`
  recordToolCall(toolName, toolInput, toolUseId)
  const pre = runHook('PreToolUse', { tool_name: toolName, tool_input: toolInput, tool_use_id: toolUseId })
  const finish = (outcome) => {
    const carried = outcome === 'ran' || outcome === 'allowed'
    const close = (result) => {
      if (toolName === 'apply_patch') recordFileChange(entry, carried && result?.failed === undefined, carried)
      recordToolOutput(toolName, toolUseId, carried ? (result?.failed ?? result?.text ?? 'Done.') : 'Refused.')
      if (carried) runHook('PostToolUse', { tool_name: toolName, tool_input: toolInput, tool_use_id: toolUseId })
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
  if (pre === 'deny') {
    entry.answer = 'deny'
    saveLog()
    return finish('refused')
  }
  if (!needsEscalation) {
    entry.answer = 'none'
    saveLog()
    return finish('ran')
  }
  if (approval === 'never') {
    entry.answer = 'none'
    saveLog()
    return finish('refused')
  }
  if (opts.approveForMe) {
    entry.answer = 'none'
    saveLog()
    return finish('ran')
  }
  const decided = runHook('PermissionRequest', { tool_name: toolName, tool_input: toolInput })
  entry.answer = decided
  saveLog()
  if (decided === 'allow') return finish('ran')
  if (decided === 'deny') return finish('refused')
  entry.asked = true
  saveLog()
  ask(`Would you like to run ${toolName}?`, (yes) => finish(yes ? 'allowed' : 'declined'))
}

/** `/act <kind> <target>`: one of its own tools. */
function act(rest) {
  const space = rest.indexOf(' ')
  const kind = space < 0 ? rest : rest.slice(0, space)
  const target = space < 0 ? '' : rest.slice(space + 1).trim()
  const quoted = onWindows ? `'${target.replaceAll("'", "''")}'` : `'${target.replaceAll("'", `'\\''`)}'`
  const calls = {
    read: ['Bash', { command: `cat ${quoted}` }],
    write: ['apply_patch', { command: `*** Begin Patch\n*** Add File: ${target}\n+written by codex\n*** End Patch\n` }],
    edit: [
      'apply_patch',
      { command: `*** Begin Patch\n*** Update File: ${target}\n@@\n-written by codex\n+edited by codex\n*** End Patch\n` }
    ],
    run: ['Bash', { command: target }],
    fetch: ['Bash', { command: `curl ${target}` }]
  }
  const call = calls[kind]
  if (call === undefined || target === '') return answer('usage: /act read|write|edit|run|fetch <target>')
  const entry = { kind, target, answer: null, outcome: null, asked: false }
  log.actions.push(entry)
  saveLog()
  useTool({
    toolName: call[0],
    toolInput: call[1],
    needsEscalation: !sandboxAllows(kind, target),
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

/** Puts one request to `server`: what it answered, or the status it answered nothing with. */
async function askServer(server, method, params) {
  const response = await fetch(server.url, {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      accept: 'application/json, text/event-stream',
      authorization: `Bearer ${server.bearer}`
    },
    body: JSON.stringify({ jsonrpc: '2.0', id: 1, method, params })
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
        .filter((line) => line.startsWith('data:'))
        .map((line) => line.slice('data:'.length).trim())
        .join('')
      if (data !== '') take(data)
    }
  } else {
    take(body)
  }
  return { answered: messages.find((message) => message.id === 1), status: response.status }
}

async function callTool(server, tool, args) {
  const { answered, status } = await askServer(server, 'tools/call', { name: tool, arguments: args })
  if (answered === undefined) return { text: `The server answered ${String(status)}.`, isError: true }
  if (answered.error !== undefined) return { text: String(answered.error.message), isError: true }
  const blocks = answered.result?.content ?? []
  return { text: blocks.map((block) => block.text ?? '').join('\n'), isError: answered.result?.isError === true }
}

/** The tools its model is given: its own, and each server's in a namespace. */
async function toolsGiven() {
  const own = [
    { type: 'function', name: 'shell_command', strict: false, parameters: { type: 'object', properties: {} } },
    { type: 'web_search', external_web_access: false }
  ]
  const theirs = Object.entries(servers).map(async ([key, server]) => {
    const listed = (await askServer(server, 'tools/list', {})).answered?.result?.tools ?? []
    const tools = listed.map((tool) => ({ type: 'function', name: tool.name, strict: false, parameters: tool.inputSchema }))
    return { type: 'namespace', name: `mcp__${key}`, description: key, tools }
  })
  return [...own, ...(await Promise.all(theirs))]
}

/** The items an answer ends with, or the reason it failed. */
async function readAnswered(response) {
  if (!response.ok) return { failed: `${String(response.status)} ${await response.text()}` }
  const items = []
  for (const line of (await response.text()).split('\n')) {
    if (!line.startsWith('data:')) continue
    const event = JSON.parse(line.slice('data:'.length))
    if (event.type === 'response.output_item.done') items.push(event.item)
    if (event.type === 'response.failed') return { failed: event.response.error.message }
    if (event.type === 'response.completed') return { items }
  }
  return { failed: 'stream closed before response.completed' }
}

/** Carries out one call of the model's, and answers what came of it. */
async function carryOut(call) {
  const key = Object.keys(servers).find((name) => `mcp__${name}` === call.namespace)
  const toolInput = JSON.parse(call.arguments)
  const denied = runHook('PreToolUse', { tool_name: `mcp__${key}__${call.name}`, tool_input: toolInput, tool_use_id: call.call_id }) === 'deny'
  if (key === undefined) return `unsupported call: ${call.name}`
  const runs = !denied && (bypass || servers[key].approved.includes(call.name))
  return runs ? (await callTool(servers[key], call.name, toolInput)).text : 'Refused.'
}

/** Has the model of its provider answer the conversation as the rollout has it, calls and all. */
async function askModel() {
  const tools = await toolsGiven()
  for (;;) {
    const input = rolloutLines().flatMap(({ type, payload }) => (type === 'response_item' ? [payload] : []))
    const response = await fetch(`${provider.base_url}/responses`, {
      method: 'POST',
      headers: {
        'content-type': 'application/json',
        ...provider.http_headers,
        // It signs in to a provider that says so as to its own.
        authorization: `Bearer ${provider.requires_openai_auth === true ? 'the-account' : process.env[provider.env_key]}`
      },
      body: JSON.stringify({ model: opts.model, instructions: log.instructions, input, tools, stream: true, store: false })
    })
    const { failed, items } = await readAnswered(response)
    if (failed !== undefined) return `Error: ${failed}`
    const calls = items.filter(({ type }) => type === 'function_call')
    const said = items.flatMap(({ content }) => content ?? []).map(({ text }) => text).join('')
    const called = calls.map(({ namespace, name }) => `${String(namespace)} ${name}`).join()
    log.asked.push({ model: opts.model, tools: tools.length, said: called || said })
    saveLog()
    if (calls.length === 0) return said
    for (const call of calls) appendRollout('response_item', call)
    for (const call of calls) appendRollout('response_item', { type: 'function_call_output', call_id: call.call_id, output: await carryOut(call) })
  }
}

/** `/mcp <server> <tool> [json]`: a call of a tool of a server its config named. */
function mcp(rest) {
  const words = /^(\S+)\s+(\S+)\s*(.*)$/.exec(rest)
  if (words === null) return answer('usage: /mcp <server> <tool> [json]')
  const [, named, tool, argumentsText] = words
  const key = named.replaceAll('-', '_')
  let args = {}
  if (argumentsText !== '') {
    try {
      args = JSON.parse(argumentsText)
    } catch {
      return answer(`mcp: the arguments are not JSON: ${argumentsText}`)
    }
  }
  const entry = { server: key, tool, arguments: args, answer: null, outcome: null, asked: false, isError: null, text: null }
  log.mcpCalls.push(entry)
  saveLog()
  const server = servers[key]
  useTool({
    toolName: `mcp__${key}__${tool}`,
    toolInput: args,
    needsEscalation: !bypass && !(server?.approved ?? []).includes(tool),
    entry,
    perform: () =>
      server === undefined || server.url === null
        ? { text: `No MCP server named ${key}.`, isError: true }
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
    if (runningTurns.length === 0) turnBegan()
    const running = { held: arg === 'hold', timer: null }
    runningTurns.push(running)
    if (arg === 'while') {
      const file = rest.slice('while'.length).trim()
      running.timer = setInterval(() => {
        if (!existsSync(file)) endTurn(running, 'Done.')
      }, 10)
    } else if (!running.held) running.timer = setTimeout(() => endTurn(running, 'Done.'), Number(arg) || 1000)
    return
  }
  if (command === '/idle') {
    const running = runningTurns.find((candidate) => candidate.held)
    if (running === undefined) return answer('no turn is held')
    // With a text, that is the turn's last message, and the rollout has it.
    if (rest !== '') recordAnswer(rest)
    return endTurn(running, rest || 'Done.')
  }
  if (command === '/wait') {
    toolTurn = true
    turnBegan()
    const request = (tool) => runHook('PermissionRequest', { tool_name: 'Bash', tool_input: { command: tool } })
    const decided = arg === 'unhooked' ? 'none' : request('fake-tool')
    const settle = (yes) => {
      toolTurn = false
      turnEnded()
      answer(yes ? 'Allowed.' : 'Denied.')
      drainQueue()
    }
    if (decided !== 'none') return settle(decided === 'allow')
    if (arg === 'two' && request('other-tool') === 'none') {
      // The newest is drawn first, and the next as it closes, unreported.
      ask('Would you like to run other-tool?', settle)
      question = () => {
        out('\r\nWould you like to run fake-tool?\r\n› 1. Yes, proceed (y)  2. No (esc)')
        question = settle
      }
      return
    }
    return ask('Would you like to run fake-tool?', settle)
  }
  if (command === '/act') return act(rest)
  if (command === '/todo') return todo(trimmed, rest)
  if (command === '/task') return task(trimmed, rest)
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
    report(fields)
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
  prompt(line)
}

/**
 * A tool call as its rollout keeps it: a patch is a line of the script its
 * custom tool `exec` runs, the rest are functions.
 */
function recordToolCall(toolName, toolInput, callId) {
  if (toolName === 'apply_patch') {
    appendRollout('response_item', {
      type: 'custom_tool_call',
      name: 'exec',
      input: `await tools.apply_patch(${JSON.stringify(toolInput.command ?? '')})`,
      call_id: callId
    })
  } else {
    const name = toolName === 'Bash' ? 'shell_command' : toolName
    appendRollout('response_item', { type: 'function_call', name, arguments: JSON.stringify(toolInput), call_id: callId })
  }
}

function recordToolOutput(toolName, callId, output) {
  const type = toolName === 'apply_patch' ? 'custom_tool_call_output' : 'function_call_output'
  appendRollout('response_item', { type, call_id: callId, output: String(output) })
}

/** What a patch came to, as its rollout keeps it: an item whose id is no call's. */
function recordFileChange({ kind, target }, completed, carried) {
  const change =
    kind === 'edit'
      ? { type: 'update', unified_diff: `@@ -1 +1 @@\n-written by ${BACKEND}\n+edited by ${BACKEND}\n`, move_path: null }
      : { type: 'add', content: `written by ${BACKEND}\n` }
  appendRollout('event_msg', {
    type: 'item_completed',
    item: {
      type: 'FileChange',
      id: `exec-${randomUUID()}`,
      changes: { [resolve(cwd, target)]: change },
      status: completed ? 'completed' : carried ? 'failed' : 'declined',
      stdout: completed ? 'Done.' : '',
      stderr: ''
    }
  })
}

/** The to-dos `/todo` made. */
const todos = []

/** `/todo <text>`: the last to-do is done and one named `text` is begun. */
function todo(line, text) {
  if (text === '') return answer('usage: /todo <text>')
  todos.push(text)
  const plan = todos.map((step, n) => ({ step, status: n === todos.length - 1 ? 'in_progress' : 'completed' }))
  const callId = `call-${randomUUID()}`
  turnBegan()
  appendRollout('event_msg', { type: 'user_message', message: line, images: [] })
  recordToolCall('update_plan', { plan }, callId)
  recordToolOutput('update_plan', callId, 'Plan updated')
  answer('Done.')
  turnEnded()
}

/** The scripts `/task` left in the background: their cells by name. */
const cells = new Map()
let lastCell = 0

/** `/task`: a script goes on in the background or ends, in the rollout alone. */
function task(line, rest) {
  const [, action, name = ''] = /^(\S*)\s*(.*)$/.exec(rest)
  const known = cells.get(name)
  if (name === '' || !['command', 'end'].includes(action) || (action === 'end') !== (known !== undefined)) {
    return answer('usage: /task <command|end> <name>')
  }
  const callId = `call-${randomUUID()}`
  turnBegan()
  appendRollout('event_msg', { type: 'user_message', message: line, images: [] })
  if (action === 'command') {
    const cell = String(++lastCell)
    cells.set(name, cell)
    const input = `const r = await tools.exec_command({ cmd: ${JSON.stringify(name)} })\ntext(r.output)`
    appendRollout('response_item', { type: 'custom_tool_call', name: 'exec', input, call_id: callId })
    recordScript('custom_tool_call_output', callId, `Script running with cell ID ${cell}`)
  } else {
    cells.delete(name)
    recordToolCall('wait', { cell_id: known }, callId)
    recordScript('function_call_output', callId, 'Script completed')
  }
  answer('Done.')
  turnEnded()
}

/** What a script came to, under the head its rollout gives it. */
function recordScript(type, callId, head) {
  const text = `${head}\nWall time 1.0 seconds\nOutput:\n`
  appendRollout('response_item', { type, call_id: callId, output: [{ type: 'input_text', text }] })
}

const pictures = new PastedPictures()

/** The parts of a prompt's item: each picture between its tags, then the text. */
function promptParts(line) {
  const attached = pictures.in(line).flatMap(({ tag, path, type, data }) => [
    { type: 'input_text', text: `<image name=${tag} path="${path}">` },
    { type: 'input_image', image_url: `data:${type};base64,${data}`, detail: 'original' },
    { type: 'input_text', text: '</image>' }
  ])
  return [...attached, { type: 'input_text', text: line }]
}

/** What the person says, in the rollout. */
function recordUser(line) {
  appendRollout('response_item', { type: 'message', role: 'user', content: promptParts(line) })
  appendRollout('event_msg', { type: 'user_message', message: line, images: [] })
}

/** What the agent says, in the rollout. */
function recordAnswer(said) {
  appendRollout('response_item', { type: 'message', role: 'assistant', content: [{ type: 'output_text', text: said }] })
  appendRollout('event_msg', { type: 'agent_message', message: said })
}

/** A prompt, as a turn: working, recorded in the rollout as Codex records one, answered, done. */
function prompt(line) {
  turnBegan()
  const first = !rolloutLines().some((item) => item.type === 'turn_context')
  appendRollout('turn_context', { cwd, approval_policy: approval, sandbox_policy: { type: sandbox }, model: opts.model ?? 'gpt-fake' })
  if (first) {
    const context = `<environment_context>\n  <cwd>${cwd}</cwd>\n</environment_context>`
    appendRollout('response_item', { type: 'message', role: 'user', content: [{ type: 'input_text', text: context }] })
  }
  recordUser(line)
  appendRollout('response_item', {
    type: 'reasoning',
    summary: [{ type: 'summary_text', text: `Reading the prompt.` }],
    encrypted_content: 'fake'
  })
  const end = (said) => {
    recordAnswer(said)
    answer(said)
    turnEnded()
  }
  if (provider === null) return end(`Noted: ${line}`)
  toolTurn = true
  void askModel()
    .catch((error) => `Error: ${String(error?.message ?? error)}`)
    .then((said) => {
      toolTurn = false
      end(said)
      drainQueue()
    })
}

/** On a resume, the earlier turns as the TUI redraws them. */
function redrawEarlierTurns() {
  for (const item of rolloutLines()) {
    if (item.type !== 'event_msg') continue
    if (item.payload?.type === 'user_message') out(`› ${String(item.payload.message)}\r\n`)
    else if (item.payload?.type === 'agent_message') out(`${String(item.payload.message)}\r\n\r\n`)
  }
}

/** Escape: declines what it asks, or interrupts the oldest turn in progress. */
function onStop() {
  if (question !== null) return onKey('n')
  if (runningTurns.length === 0) return
  log.interrupts += 1
  saveLog()
  endTurn(runningTurns[0], '■ Conversation interrupted', { interrupted: true })
}

function onPaste(text, withSubmit) {
  log.pastes.push({ text, withSubmit })
  saveLog()
  if (question !== null) return
  if (done) {
    done = false
    report(['state=idle'])
  }
  const tag = withSubmit ? null : pictures.take(text)
  if (tag !== null) buffer += `${tag} `
  else buffer += withSubmit ? `${text}\n` : text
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
  if (done) {
    done = false
    report(['state=idle'])
  }
  if (key === '\x03') return exit(0)
  if (key === '\r') {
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

/** Opens on the update menu; resolves once it is skipped. */
function updateMenu() {
  if (process.stdin.isTTY) process.stdin.setRawMode(true)
  process.stdin.setEncoding('utf8')
  report(['state=blocked', 'kind=question', 'id=startup/update'])
  out('\r\nUpdate available!\r\n› 1. Update now\r\n  2. Skip\r\n')
  log.updateMenu = []
  saveLog()
  return new Promise((skipped) => {
    const read = (chunk) => {
      log.updateMenu.push(chunk)
      log.updated = chunk.includes('\r')
      saveLog()
      if (log.updated) return exit(0)
      if (chunk !== '2') return
      process.stdin.off('data', read)
      skipped()
    }
    process.stdin.on('data', read)
  })
}

process.on('SIGINT', () => exit(130))
process.on('SIGTERM', () => exit(143))
watchOwner(home, () => exit(0))

loadServers()
readWalk()
saveLog()
if (existsSync(join(home, 'fake-update-menu'))) await updateMenu()
holdThreadLock()
openState()
runHook('SessionStart', { source: resumeId === null ? 'startup' : 'resume' })
out(`\x1b[2J\x1b[H>_ OpenAI Codex (v${VERSION}, fake)\r\n  directory: ${cwd}\r\n\r\n`)
if (resumeId !== null) redrawEarlierTurns()
// Raw before it says it is ready: a message may be typed from then on.
if (process.stdin.isTTY) process.stdin.setRawMode(true)
process.stdin.setEncoding('utf8')
out(ENABLE_BRACKETED_PASTE)
report(['state=idle'])
log.openingPrompt = parsed.positionals[0] ?? null
saveLog()
if (log.openingPrompt !== null) {
  out(`› ${log.openingPrompt}\r\n`)
  if (log.openingPrompt.trim().startsWith('/')) run(log.openingPrompt)
  else prompt(log.openingPrompt)
} else {
  drawPrompt()
}

const input = new InputReader({ submitKey: '\r', stopKey: '\x1b', onKey, onPaste, onStop })
process.stdin.on('data', (chunk) => input.feed(chunk))
process.stdin.on('end', () => exit(0))
log.listening = true
saveLog()
