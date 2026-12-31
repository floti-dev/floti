// A stand-in for the `claude` CLI, used by Floti's integration and end-to-end
// tests and by the Floti host's Claude Code tests. It does what they can
// observe of the real CLI, deterministically and with no network:
//
// - `--version` and `--help` answer the way the version guard and the
//   `--session-id` capability probe expect. `FAKE_AGENT_VERSION` changes the
//   version it reports (the default is 2.1.999); so does a `fake-version` file
//   in `CLAUDE_CONFIG_DIR`, for a test that cannot set the environment of the
//   process that probes the version, when the variable is unset.
// - Its arguments are read as the real CLI's parser reads them: a variadic
//   option (`--add-dir`, `--mcp-config`, `--plugin-dir`) takes every argument
//   up to the next that starts with a dash or `--`, and whatever follows `--`
//   is the prompt. An unknown option is the CLI's own error.
// - Every `--mcp-config` and `--settings` value names a file that exists, or
//   is inline JSON, or the run fails at once with the real CLI's error.
//   The working folder's `.mcp.json` servers load beside them, unless
//   `--strict-mcp-config` is given.
// - It loads settings (the user's, the project's and `--settings`) and
//   instruction files as the CLI does: every CLAUDE.md from the working folder
//   up, and an AGENTS.md only where no CLAUDE.md sits in its folder or above,
//   unless the settings set `instructionFiles` to `claude-md-and-agents-md`,
//   when both load, each once. `--append-system-prompt-file` is read and
//   logged as composed instructions.
// - It runs the command hooks every settings source gives (`hooks`, by event,
//   with a matcher where the event takes one) as Claude Code 2.1.337 was
//   measured running them: through bash (Git Bash on Windows, as
//   `CLAUDE_CODE_GIT_BASH_PATH` or the `git` on the PATH finds it), with the
//   event as JSON on its input (`session_id`, `transcript_path`, `cwd`,
//   `permission_mode` (`default` for manual), `hook_event_name` and the
//   event's own fields) and `CLAUDE_PID` in its environment. It runs
//   SessionStart when it starts, PermissionRequest when it draws a permission
//   prompt, and around `/act`: UserPromptSubmit, PreToolUse, PostToolUse when
//   the tool ran, and Stop. A PreToolUse hook answers with
//   `hookSpecificOutput.permissionDecision` allow, ask or deny; no output, or
//   a failed hook (any exit but 0 and 2, a missing program among them), is no
//   answer; exit 2 refuses. Its own deny rules (`--disallowedTools`, the
//   settings' `permissions.deny`) refuse whatever a hook answers; a hook's
//   ask shows its prompt in every mode; plan refuses a write even a hook
//   allows; with no answer its own allow rules and mode decide, its
//   classifier allowing a command in plan and auto. FLOTI_LAUNCH_DIR is
//   logged as `launchDir`, each hook run in `hooks` as `{ event, answer, runs }` (`hookEnd`).
// - An interactive run draws a prompt, echoes what is typed, and writes the
//   files a host reads: the session registry record
//   (`<config>/sessions/<pid>.json`) with a `<pid>.<hash>.key` credential
//   beside it as the real CLI keeps one, `history.jsonl`, and a transcript
//   under `projects/`.
// - A working folder holding a `fake-untrusted` file is one the CLI has not
//   been told to trust: before it writes its record it draws the trust
//   dialog and waits for Enter (Escape exits 1), as the real CLI does.
// - `--resume <id>` succeeds only in the directory the conversation was
//   recorded in, as the real CLI does. A prompt given with it is the next turn,
//   and is logged as `openingPrompt` with `resumed` true.
// - `--remote-control [name]` is taken as the real CLI takes it, and the name it
//   was given is logged as `remoteControl` ('' for the flag alone, null when
//   absent). The other fake agent has no Remote Control.
// - `mcp add-json`, `mcp remove` and `mcp list` read and write the files the
//   real CLI does: the working folder's `.mcp.json`, and the global config,
//   `.claude.json` in `CLAUDE_CONFIG_DIR` when that is set and in the home
//   folder otherwise. `doctor` prints a report and exits 0, or prints and
//   exits with what `<config>/fake-doctor.json` says ({ output, exitCode,
//   held }).
// - `--bg` runs a background session as the real CLI's does, as far as its
//   record shows: a record with `"kind": "bg"`, a `jobId` (the first eight
//   characters of its conversation id) and `"unwatched": true`, and no
//   prompt. It runs until its record is gone or its owner has exited.
//   `attach <job|name>` shows one in its terminal: it marks the record
//   watched, logs `attached` (the job) in its run log, prints a line naming
//   it, and exits on `/exit`, at the end of its input, or once the record is
//   gone. `stop <job>` removes the record, which ends the background run, and
//   prints `Stopped <job>`; either exits 1 with the real CLI's sentence when
//   no record names the job. Both read the `.json` records only.
//
// Everything it was given, loaded and received is written to
// `<config>/fake-agent/<pid>.json` in the shared run-log shape (`common.mjs`),
// so a test can assert what reached the session without reading the screen.
// The results it took as new turns are in `turns`, as `{ kind, text }`.
//
// An interactive run, and the child `/child` starts, exit once the test
// process that owns them is gone: the one a `test-owner` file names in the
// config folder or a folder above it (`watchOwner` in `common.mjs`).
//
// Its input is Claude Code's: it asks its terminal for bracketed paste, takes
// a paste as one block whose newlines do not submit, submits on CR, and ends a
// running turn on Escape. A CR that arrives in the same read as a paste's end
// is part of the paste, so a host that wants the paste submitted presses CR in
// a read of its own after a pause. Text submitted while a turn runs is queued
// and taken as the next turn once that one ends, or read at once, during the
// turn, on Ctrl+X Ctrl+S. The run log records each
// (`pastes`, `submitKeys`, `prompts`, `queued`, `interrupts`; `common.mjs`).
// A paste that is a picture's path alone attaches the picture.
// It reports idle only once it reads what is typed, raw, as the real CLI
// does: text typed sooner would meet a terminal still in line mode, which
// turns CR into LF. A number in `<config>/fake-start-delay-ms` makes getting
// ready to read take that much longer, as a slow machine's start does. While
// `<config>/fake-hold-reading` exists, each time it says it is idle it reads
// nothing more until the file is gone, as a loaded machine that does not
// schedule it at once: what is typed meanwhile arrives in one read.
//
// Commands typed at its prompt:
//   /exit        exit 0
//   /crash [code]  exit with code, 3 when none; a crash with a large code, such as
//                  /crash -1073741819 (0xC0000005 on Windows), ends the way a
//                  crashed Windows program does
//   /wait        report status "waiting" at its permission prompt until it is
//                answered: Enter or y is yes, Escape or n is no; everything
//                else typed, pasted or pressed is ignored until then
//   /wait two    the same with two prompts, each asked of the hook before the
//                first is drawn: the second follows as the first is answered,
//                and its record does not move between them
//   /wait unhooked  the same with a prompt no hook runs for, as its prompts
//                for the sandbox's network and for a folder's trust are
//   /act <kind> <target>  one of its tools as a turn, its hooks and rules
//                deciding: `read <path>` (Read), `write <path>` (Write),
//                `edit <path>` (Edit, of what `write` wrote),
//                `notebook <path>` (NotebookEdit), `run <command line>`
//                (Bash) or `fetch <url>` (WebFetch). Carried out, a write
//                or a notebook edit writes the file and the rest reach
//                nothing; refused, it answers `Refused.`; asked, it holds at
//                its prompt as `/wait` does and y carries it out. Each is
//                logged in `actions` as `{ kind, target, answer, outcome, asked }`,
//                the outcome `ran`, `refused`, `allowed` or `declined`.
//   /uses <tokens> [model]  a turn whose answer, and every one after it, says
//                 its request read that many tokens, by that model
//   /compact      its context is compacted to a tenth, as its transcript says
//   /todo <text>  a turn that marks its last to-do done and starts one named
//                <text>, recorded as TaskCreate and TaskUpdate calls
//   /busy <ms>   report status "busy" for that long, or until Escape
//   /busy hold   report status "busy" until `/idle` is typed or Escape is
//                pressed, so a test ends the turn when it means to and not
//                after a time
//   /idle [text] end the oldest turn `/busy hold` began and answer `Done.`, or
//                `text`, which the transcript is given as its last message
//   /child       start a long-running child process, for process-tree tests
//   /serve <port>  start a child serving HTTP on 127.0.0.1 at that port (any
//                free one for 0) and answer `serving <port>`: a GET is
//                answered with a line naming it, a POST with its body, byte
//                for byte. It exits with the test that owns it.
//   /flood <n>   write n numbered lines (`flood 000000 ...`) at once, then
//                answer `flood done`
//   /full-screen [rows] [lines]  draw a full-screen program with that many
//                `lines` of history (500), which one step of the wheel moves by
//                `rows` (3) and each more by one, until Ctrl+C (`full-screen.mjs`)
//   /shell <command>  run the command in the shell, as the CLI's shell tool
//                does, with the session's own environment and folder, and
//                answer `shell <exit code>`. Its output and exit code are
//                logged in `shell`.
//   /mcp <server> <tool> [json]  call a tool of an MCP server it loaded from
//                `--mcp-config`, with the JSON object as its arguments and a
//                progress token, and answer the tool's text. It is busy while
//                the call is out. A call still unanswered after
//                `CLAUDE_CODE_MCP_AUTO_BACKGROUND_MS` (two minutes unless the
//                environment says) is moved to the background, as the real
//                CLI moves a long MCP call: the session goes idle, and the
//                result is taken as a new turn once it arrives and the
//                session is idle. Each call is logged in `mcpCalls`, with
//                whether it was moved and how many progress notifications it
//                was sent.
//                From version 2.1.304, when the real CLI offers MCP tasks, the
//                call is made at MCP revision 2026-07-28 with request metadata
//                declaring the `io.modelcontextprotocol/tasks` extension, as
//                the CLI declares it to every server; a family that answers a
//                plain result is taken as before. A CreateTaskResult makes the
//                session idle at once, as a call moved to the background does.
//                The fake then polls `tasks/get` at the task's
//                `pollIntervalMs`, and once it is completed takes its result as
//                the next turn (`mcp`, `<tool> finished: <text>`) when the
//                session is idle. A task that failed or was cancelled, or that
//                the server does not know, is taken as a failed call
//                (`<tool> failed: <message>`). The call's task id, last
//                status and polls are in `mcpCalls` (`taskId`, `taskStatus`,
//                `polls`). Below 2.1.304 every call is made as before.
//   /report <done|stuck|note> <text>  report to the parent that started it, as a
//                child does with `agents_report`: a tools/call POSTed to the
//                address in `FLOTI_AGENT_URL` with the token in
//                `FLOTI_AGENT_TOKEN`, the way `floti agent` reaches the
//                family from a session's shell, and answer `ok <the tool's
//                text>` or `error <the tool's text>`. It is busy while the
//                call is out, so it is a turn that ends with a report. With
//                either variable unset it answers saying so and calls nothing.
//                Each call is logged in `reports`, as `{ state, text, isError,
//                answer, progress }`; `isError` and `answer` are null while
//                the call is out.
//   /bg <command>  run the command in the shell as a background command: the
//                session is idle at once, and its output is taken as a new
//                turn when it finishes, as the real CLI wakes a session. Each
//                is logged in `background`.
//   /behind      hand back with a background task that runs for as long as the
//                session does: from then on its status at rest is `shell`,
//                where it would be `idle`
//   /task <command|monitor|agent> <name>  record that a background shell, a
//                monitor or a subagent of that name was started, as the real
//                CLI's transcript does; nothing runs. Its status at rest is
//                `shell` until each has ended.
//   /task line <command line>  the same for a background shell the agent
//                called nothing; it goes by its command line
//   /task write <text>  the last background shell started writes a line to its
//                output, which it holds open until it ends
//   /task <end|stop> <name>  record that it ended by itself, or that the
//                session stopped it
//   /clear       move to a new conversation id under the same process, and
//                register under it, as the real CLI does
//   /links       ask for mouse and focus reports, as the real CLI's fullscreen
//                interface does, and print a link two ways: as an OSC 8
//                hyperlink when FORCE_HYPERLINK says the terminal shows them
//                (plain text otherwise), and as a bare web address. Mouse
//                reports received from then on are logged in `mouse`.
//   anything else  is a prompt: recorded in history and the transcript, answered

import { spawn, spawnSync } from 'node:child_process'
import { createHash, randomUUID } from 'node:crypto'
import {
  appendFileSync,
  closeSync,
  existsSync,
  mkdirSync,
  openSync,
  readdirSync,
  readFileSync,
  realpathSync,
  rmSync,
  statSync,
  writeFileSync,
  writeSync
} from 'node:fs'
import { homedir } from 'node:os'
import { dirname, isAbsolute, join, relative, resolve } from 'node:path'
import {
  childScript,
  ENABLE_BRACKETED_PASTE,
  fakeVersion,
  holdReading,
  hookEnd,
  InputReader,
  parseArgv,
  PastedPictures,
  RunLog,
  runShell,
  UsageError,
  watchOwner,
  writeJsonAtomically
} from './common.mjs'
import { openFullScreen } from './full-screen.mjs'

const BACKEND = 'claude-code'

/**
 * The version a test gave through the config folder (`<config>/fake-version`),
 * for a test that runs the fake in a process whose environment it cannot set:
 * the version probe and the session both read the folder they are given.
 */
function configuredVersion() {
  const folder = (process.env.CLAUDE_CONFIG_DIR ?? '').trim()
  if (folder === '') return undefined
  try {
    return readFileSync(join(folder, 'fake-version'), 'utf8').trim() || undefined
  } catch {
    return undefined
  }
}

const VERSION = fakeVersion(configuredVersion() ?? '2.1.999')

/** Whether a version is at or after `from`, both as `major.minor.patch`. */
function versionAtLeast(version, from) {
  const have = version.split('.').map(Number)
  const need = from.split('.').map(Number)
  for (let part = 0; part < need.length; part += 1) {
    const [a, b] = [have[part] ?? 0, need[part]]
    if (a !== b) return a > b
  }
  return true
}

/** The CLI offers MCP tasks (a public beta) from this version. */
const OFFERS_TASKS = versionAtLeast(VERSION, '2.1.304')
const argv = process.argv.slice(2)
const out = (text) => process.stdout.write(text)

/** The real CLI's options, as its parser declares them. */
const OPTION_SPEC = (() => {
  const options = {}
  const add = (spellings, key, arity) => {
    for (const spelling of spellings) options[spelling] = { key, arity }
  }
  add(['-v', '--version'], 'version', 'flag')
  add(['-h', '--help'], 'help', 'flag')
  add(['-p', '--print'], 'print', 'flag')
  add(['-c', '--continue'], 'continue', 'flag')
  add(['--verbose'], 'verbose', 'flag')
  add(['--dangerously-skip-permissions'], 'skipPermissions', 'flag')
  add(['--bg', '--background'], 'background', 'flag')
  add(['--strict-mcp-config'], 'strictMcpConfig', 'flag')
  add(['--fork-session'], 'forkSession', 'flag')
  add(['--ide'], 'ide', 'flag')
  add(['-r', '--resume'], 'resume', 'optional')
  add(['-d', '--debug'], 'debug', 'optional')
  add(['--remote-control'], 'remoteControl', 'optional')
  add(['--session-id'], 'sessionId', 'value')
  add(['-n', '--name'], 'name', 'value')
  add(['--model'], 'model', 'value')
  add(['--fallback-model'], 'fallbackModel', 'value')
  add(['--effort'], 'effort', 'value')
  add(['--agent'], 'agent', 'value')
  add(['--agents'], 'agents', 'value')
  add(['--permission-mode'], 'permissionMode', 'value')
  add(['--settings'], 'settings', 'value')
  add(['--setting-sources'], 'settingSources', 'value')
  add(['--system-prompt'], 'systemPrompt', 'value')
  add(['--append-system-prompt'], 'appendSystemPrompt', 'value')
  add(['--append-system-prompt-file'], 'appendSystemPromptFile', 'value')
  add(['--output-format'], 'outputFormat', 'value')
  add(['--input-format'], 'inputFormat', 'value')
  add(['--add-dir'], 'addDir', 'variadic')
  add(['--mcp-config'], 'mcpConfig', 'variadic')
  // One path per flag, repeated for more (`--plugin-dir A --plugin-dir B`), as
  // the real CLI's `--help` declares it.
  add(['--plugin-dir'], 'pluginDir', 'value')
  add(['--allowedTools', '--allowed-tools'], 'allowedTools', 'variadic')
  add(['--disallowedTools', '--disallowed-tools'], 'disallowedTools', 'variadic')
  add(['--tools'], 'tools', 'variadic')
  add(['--betas'], 'betas', 'variadic')
  return {
    options,
    commands: ['mcp', 'config', 'doctor', 'update', 'install', 'plugin', 'setup-token', 'attach', 'stop']
  }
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
  out(`${VERSION} (Claude Code)\n`)
  process.exit(0)
}

if (opts.help) {
  out(
    [
      'Usage: claude [options] [command] [prompt]',
      '',
      'Arguments:',
      '  prompt                                  Your prompt',
      '',
      'Options:',
      '  -r, --resume [sessionId]                Resume a conversation',
      '  --session-id <uuid>                     Use a specific session ID for the conversation',
      '  -n, --name <name>                       Name the session',
      '  --remote-control [name]                 Start an interactive session with Remote Control enabled (optionally named)',
      '  --model <model>                         Model for the current session',
      '  --effort <level>                        Effort level for the current session',
      '  --agent <agent>                         Agent for the current session',
      '  --permission-mode <mode>                Permission mode to use for the session',
      '  --settings <file-or-json>               Path to a settings JSON file or a JSON string to load additional settings from',
      '  --append-system-prompt-file <file>      Append the contents of a file to the system prompt',
      '  --mcp-config <configs...>               Load MCP servers from JSON files or strings',
      '  --add-dir <directories...>              Additional directories to allow tool access to',
      '  --plugin-dir <paths...>                 Load plugins from directories',
      '  -v, --version                           Output the version number',
      '  -h, --help                              Display help for command',
      ''
    ].join('\n')
  )
  process.exit(0)
}

// `claude mcp add-json <name> <json> -s <scope>` and `claude mcp remove <name>
// -s <scope>` write the file the real CLI writes for that scope: `.mcp.json` in
// the working directory for `project`, `~/.claude.json` for `user` and, under
// the working directory's entry, for `local`.
const configHome = (process.env.CLAUDE_CONFIG_DIR ?? '').trim()
const globalConfig = join(configHome || homedir(), '.claude.json')

if (parsed.command === 'mcp' && (parsed.rest[0] === 'add-json' || parsed.rest[0] === 'remove')) {
  const rest = parsed.rest
  const at = rest.indexOf('-s')
  const scope = at >= 0 ? rest[at + 1] : 'local'
  const name = rest[1]
  const file = scope === 'project' ? join(process.cwd(), '.mcp.json') : globalConfig
  const document = existsSync(file) ? JSON.parse(readFileSync(file, 'utf8') || '{}') : {}
  const holder = scope === 'local' ? (((document.projects ??= {})[process.cwd()]) ??= {}) : document
  const servers = (holder.mcpServers ??= {})
  if (rest[0] === 'add-json') {
    servers[name] = JSON.parse(rest[2])
    out(`Added stdio MCP server ${name} to ${scope} config\n`)
  } else {
    if (!(name in servers)) {
      process.stderr.write(`No MCP server named ${name} in ${scope} config\n`)
      process.exit(1)
    }
    delete servers[name]
    out(`Removed MCP server ${name} from ${scope} config\n`)
  }
  writeFileSync(file, `${JSON.stringify(document, null, 2)}\n`)
  process.exit(0)
}

// `claude mcp list`: every server a session here could load, one a line, the
// way the real CLI lays its health check out.
if (parsed.command === 'mcp' && parsed.rest[0] === 'list') {
  const read = (file) => {
    try {
      return JSON.parse(readFileSync(file, 'utf8'))
    } catch {
      return {}
    }
  }
  const global = read(globalConfig)
  const local = (global.projects ?? {})[process.cwd()] ?? {}
  const servers = {
    ...(global.mcpServers ?? {}),
    ...(read(join(process.cwd(), '.mcp.json')).mcpServers ?? {}),
    ...(local.mcpServers ?? {})
  }
  const names = Object.keys(servers)
  if (names.length === 0) {
    out('No MCP servers configured. Use `claude mcp add` to add a server.\n')
  } else {
    out('Checking MCP server health...\n\n')
    for (const name of names) {
      const server = servers[name] ?? {}
      const target = server.url ?? [server.command, ...(server.args ?? [])].join(' ')
      out(`${name}: ${target} - ✓ Connected\n`)
    }
  }
  process.exit(0)
}

// `claude doctor`: a report shaped like the real one, or the one
// `<config>/fake-doctor.json` gives, with its exit code. A `held` one stands
// for the real doctor taking seconds: it writes `fake-doctor.running` beside
// the script once it has started and answers once the test has written
// `fake-doctor.release` there.
if (parsed.command === 'doctor') {
  const config = configHome || join(homedir(), '.claude')
  const scripted = join(config, 'fake-doctor.json')
  const report = existsSync(scripted)
    ? JSON.parse(readFileSync(scripted, 'utf8'))
    : {
        output: [
          'Diagnostics',
          ` └ Currently running: native (${VERSION})`,
          'Auto-update channel: latest',
          `Install path: ${process.argv[1]}`
        ].join('\n'),
        exitCode: 0
      }
  if (report.held) {
    writeFileSync(join(config, 'fake-doctor.running'), '')
    while (!existsSync(join(config, 'fake-doctor.release'))) {
      await new Promise((resolve) => setTimeout(resolve, 20))
    }
  }
  out(`${report.output}\n`)
  process.exit(report.exitCode ?? 0)
}

// `claude attach <job|name>` and `claude stop <job>`: the background session
// whose record names the job (or, for attach, the name), read from the
// `.json` records alone. The `.key` credential beside each is never opened.
if (parsed.command === 'attach' || parsed.command === 'stop') {
  const config = configHome || join(homedir(), '.claude')
  const folder = join(config, 'sessions')
  const wanted = (parsed.rest[0] ?? '').trim()
  const found = (() => {
    let files
    try {
      files = readdirSync(folder).filter((file) => file.endsWith('.json'))
    } catch {
      return null
    }
    for (const file of files) {
      try {
        const record = JSON.parse(readFileSync(join(folder, file), 'utf8'))
        if (record?.kind !== 'bg' || wanted === '') continue
        const named = parsed.command === 'attach' && record.name === wanted
        if (record.jobId === wanted || named) return { file: join(folder, file), record }
      } catch {
        // A record mid-write is skipped, as the real CLI skips one.
      }
    }
    return null
  })()
  if (found === null) {
    process.stderr.write(`No background session matches "${wanted}".\n`)
    process.exit(1)
  }
  if (parsed.command === 'stop') {
    rmSync(found.file, { force: true })
    out(`Stopped ${found.record.jobId}. Its conversation is kept: claude attach ${found.record.jobId} resumes it.\n`)
    process.exit(0)
  }
  const attachLog = new RunLog(config, { backend: BACKEND, argv, attached: found.record.jobId })
  attachLog.save()
  const mark = (unwatched) => {
    if (!existsSync(found.file)) return
    writeJsonAtomically(found.file, { ...found.record, unwatched })
  }
  mark(false)
  out(`Attached to ${found.record.name ?? found.record.jobId} (${found.record.jobId}). Type /exit to detach.\r\n`)
  const detach = () => {
    mark(true)
    process.exit(0)
  }
  let typed = ''
  process.stdin.on('data', (chunk) => {
    typed += chunk.toString()
    if (/\/exit\s*[\r\n]/.test(typed)) detach()
  })
  process.stdin.on('end', detach)
  const gone = setInterval(() => {
    if (!existsSync(found.file)) process.exit(0)
  }, 100)
  gone.unref()
  watchOwner(process.cwd(), () => process.exit(0))
  process.stdin.resume()
  // Nothing below runs: it lives on its input and its timers until it exits.
  await new Promise(() => {})
}

if (opts.background) {
  // `claude --bg`: a background session's record and nothing on screen, run
  // until a stop removes the record or the test that owns it has exited.
  const config = configHome || join(homedir(), '.claude')
  const conversation = opts.sessionId ?? randomUUID()
  const job = conversation.slice(0, 8)
  const file = join(config, 'sessions', `${String(process.pid)}.json`)
  const at = Date.now()
  mkdirSync(dirname(file), { recursive: true })
  writeJsonAtomically(file, {
    pid: process.pid,
    sessionId: conversation,
    cwd: process.cwd(),
    startedAt: at,
    version: VERSION,
    kind: 'bg',
    entrypoint: 'cli',
    ...(opts.name === undefined ? {} : { name: opts.name }),
    jobId: job,
    status: 'idle',
    statusUpdatedAt: at,
    unwatched: true
  })
  out(`Started background session ${job}.\n`)
  const stopped = setInterval(() => {
    if (!existsSync(file)) process.exit(0)
  }, 100)
  watchOwner(process.cwd(), () => {
    clearInterval(stopped)
    rmSync(file, { force: true })
    process.exit(0)
  })
  await new Promise(() => {})
}

// Any other command and a `-p` run answer nothing and succeed.
if (parsed.command !== null || opts.print) process.exit(0)

if (parsed.positionals.length > 1) {
  process.stderr.write(
    `error: too many arguments. Expected 1 argument but got ${String(parsed.positionals.length)}.\n`
  )
  process.exit(1)
}

const configDir = (process.env.CLAUDE_CONFIG_DIR ?? '').trim() || join(homedir(), '.claude')
const cwd = process.cwd()
const onWindows = process.platform === 'win32'

/** The CLI's own directory naming under `projects/`: anything not alphanumeric becomes `-`. */
const projectDirName = (dir) => dir.replace(/[^a-zA-Z0-9]/g, '-')
const sameDir = (a, b) => (onWindows ? a.toLowerCase() === b.toLowerCase() : a === b)

const isFile = (path) => {
  try {
    return statSync(path).isFile()
  } catch {
    return false
  }
}

const resumeArg = opts.resume
const resume = resumeArg === undefined ? undefined : resumeArg === true ? null : resumeArg
let sessionId = opts.sessionId ?? randomUUID()
const name = opts.name ?? null
const startedAt = Date.now()
const registryFile = join(configDir, 'sessions', `${String(process.pid)}.json`)
const keyFile = join(
  configDir,
  'sessions',
  `${String(process.pid)}.${createHash('sha256').update(String(process.pid)).digest('hex')}.key`
)
const transcriptOf = (id) => join(configDir, 'projects', projectDirName(cwd), `${id}.jsonl`)

// `sessionId` is the conversation the run began in; `current` follows a /clear.
const runLog = new RunLog(configDir, {
  backend: BACKEND,
  argv,
  sessionId,
  current: sessionId,
  resumed: resume !== undefined,
  resized: [],
  mouse: [],
  mcpCalls: [],
  reports: [],
  background: [],
  turns: [],
  launchDir: (process.env.FLOTI_LAUNCH_DIR ?? '').trim() || null,
  hooks: [],
  actions: []
})
const log = runLog.data
const saveLog = () => runLog.save()
const children = []

/** Fails the run the way the real CLI does: a message, then exit 1. */
function fail(message) {
  out(`${message}\r\n`)
  log.exitCode = 1
  saveLog()
  process.exit(1)
}

// ---------------------------------------------------------------------------
// What it loads before it draws anything
// ---------------------------------------------------------------------------

/** A JSON document from a file, or `undefined` when it is absent or not JSON. */
function readJsonFile(file) {
  try {
    return JSON.parse(readFileSync(file, 'utf8'))
  } catch {
    return undefined
  }
}

/** A value that is a file or inline JSON, as `--settings` and `--mcp-config` take. */
function fileOrJson(value, notFound) {
  if (value.trim().startsWith('{')) {
    try {
      return { path: null, value: JSON.parse(value) }
    } catch {
      return { error: `${notFound}: ${value}` }
    }
  }
  const file = resolve(cwd, value)
  if (!existsSync(file)) return { error: `${notFound}: ${file}` }
  const parsedValue = readJsonFile(file)
  if (parsedValue === undefined) return { error: `${notFound.replace('not found', 'is not valid JSON')}: ${file}` }
  return { path: file, value: parsedValue }
}

function loadSettings() {
  const sources = [
    ['user', join(configDir, 'settings.json')],
    ['project', join(cwd, '.claude', 'settings.json')],
    ['local', join(cwd, '.claude', 'settings.local.json')]
  ]
  for (const [source, file] of sources) {
    if (!isFile(file)) continue
    const value = readJsonFile(file)
    if (value !== undefined) log.settings.push({ source, path: file, value })
  }
  if (opts.settings !== undefined) {
    const found = fileOrJson(opts.settings, 'Settings file not found')
    if (found.error !== undefined) fail(`Error: ${found.error}`)
    log.settings.push({ source: 'flag', path: found.path, value: found.value })
  }
}

/**
 * The MCP servers a session loads: the working folder's `.mcp.json`, unless
 * `--strict-mcp-config` says to load only what `--mcp-config` names, then each
 * `--mcp-config` value. The real CLI asks a person to approve a project's
 * servers once per folder before the first turn; the fake loads them as
 * approved, and logs them in `mcpServers` with the rest.
 */
function loadMcpServers() {
  if (opts.strictMcpConfig !== true) {
    const project = readJsonFile(join(cwd, '.mcp.json'))?.mcpServers
    if (project !== null && typeof project === 'object') Object.assign(log.mcpServers, project)
  }
  for (const value of opts.mcpConfig ?? []) {
    const found = fileOrJson(value, 'MCP config file not found')
    if (found.error !== undefined) fail(`Error: Invalid MCP configuration:\r\n${found.error}`)
    const servers = found.value?.mcpServers
    if (servers !== null && typeof servers === 'object') Object.assign(log.mcpServers, servers)
  }
}

/** The settings' `instructionFiles`, the most specific source winning. */
function instructionMode() {
  let mode = 'claude-md'
  for (const { value } of log.settings) {
    if (value !== null && typeof value === 'object' && typeof value.instructionFiles === 'string') {
      mode = value.instructionFiles
    }
  }
  return mode
}

/**
 * The instruction files the CLI loads, outermost first: the user's CLAUDE.md,
 * then each folder from the filesystem root down to the working folder.
 */
function loadInstructions() {
  const both = instructionMode() === 'claude-md-and-agents-md'
  const seen = new Set()
  const add = (file) => {
    let key
    try {
      key = realpathSync(file)
    } catch {
      key = file
    }
    if (onWindows) key = key.toLowerCase()
    if (seen.has(key)) return
    seen.add(key)
    log.instructionFiles.push(file)
  }
  if (isFile(join(configDir, 'CLAUDE.md'))) add(join(configDir, 'CLAUDE.md'))

  const folders = []
  for (let dir = cwd; ; dir = dirname(dir)) {
    folders.unshift(dir)
    if (dirname(dir) === dir) break
  }
  let claudeAtOrAbove = false
  for (const dir of folders) {
    const claudeMd = join(dir, 'CLAUDE.md')
    const agentsMd = join(dir, 'AGENTS.md')
    if (isFile(claudeMd)) {
      claudeAtOrAbove = true
      add(claudeMd)
    }
    if (isFile(agentsMd) && (both || !claudeAtOrAbove)) add(agentsMd)
  }

  if (opts.appendSystemPromptFile !== undefined) {
    const file = resolve(cwd, opts.appendSystemPromptFile)
    if (!isFile(file)) fail(`Error: Append system prompt file not found: ${file}`)
    log.composedInstructions = readFileSync(file, 'utf8')
  }
}

loadSettings()
loadMcpServers()
loadInstructions()
const hookCommands = loadHooks()
log.openingPrompt = parsed.positionals[0] ?? null
// `--remote-control` alone is Remote Control without a name, which is the empty
// string here; absent is null.
log.remoteControl =
  opts.remoteControl === undefined ? null : opts.remoteControl === true ? '' : opts.remoteControl
log.allowedTools = toolRules(opts.allowedTools ?? [])
log.disallowedTools = toolRules(opts.disallowedTools ?? [])

/**
 * The tool rules in `values`. Each value may hold several, split on commas or
 * spaces outside parentheses, as the real CLI reads them: `Bash(git log:*)` is
 * one rule.
 */
function toolRules(values) {
  const rules = []
  for (const value of values) {
    let depth = 0
    let current = ''
    for (const char of value) {
      if (char === '(') depth += 1
      if (char === ')' && depth > 0) depth -= 1
      if (depth === 0 && (char === ',' || /\s/.test(char))) {
        if (current !== '') rules.push(current)
        current = ''
      } else {
        current += char
      }
    }
    if (current !== '') rules.push(current)
  }
  return rules
}

// ---------------------------------------------------------------------------
// Hooks, rules and the mode, as Claude Code 2.1.337 applies them
// ---------------------------------------------------------------------------

/**
 * The command hooks every settings source gives, by event: `{ matcher,
 * command }` each, in the order the sources load.
 */
function loadHooks() {
  const byEvent = {}
  for (const { value } of log.settings) {
    const hooks = value?.hooks
    if (hooks === null || typeof hooks !== 'object') continue
    for (const [event, entries] of Object.entries(hooks)) {
      for (const entry of Array.isArray(entries) ? entries : []) {
        for (const hook of Array.isArray(entry?.hooks) ? entry.hooks : []) {
          if (hook?.type !== 'command' || typeof hook.command !== 'string') continue
          ;(byEvent[event] ??= []).push({ matcher: entry.matcher ?? '', command: hook.command })
        }
      }
    }
  }
  return byEvent
}

/**
 * The bash Claude Code runs hook commands through: Git Bash on Windows (the
 * one `CLAUDE_CODE_GIT_BASH_PATH` names, else the one beside `git` on the
 * PATH), `bash` elsewhere. `null` when there is none.
 */
const hookShell = (() => {
  if (!onWindows) return 'bash'
  const named = (process.env.CLAUDE_CODE_GIT_BASH_PATH ?? '').trim()
  if (named !== '') return isFile(named) ? named : null
  for (const dir of (process.env.PATH ?? '').split(';').filter((dir) => dir !== '')) {
    if (!isFile(join(dir, 'git.exe'))) continue
    for (const root of [dirname(dir), dirname(dirname(dir))]) {
      const bash = join(root, 'bin', 'bash.exe')
      if (isFile(bash)) return bash
    }
  }
  return null
})()

/** The mode as Claude Code runs in it, and as its hook events name it. */
const mode = (() => {
  const named = opts.permissionMode ?? 'default'
  return named === 'manual' ? 'default' : named
})()

/**
 * Runs every hook for `event` whose matcher takes `toolName`, through bash,
 * with the event as Claude Code writes it on its input and `CLAUDE_PID` in
 * its environment, and answers what a PreToolUse hook decided: `allow`,
 * `ask` or `deny`, or `none` for no output, a hook that failed without
 * blocking (any exit but 0 and 2), or no hook at all. Exit 2 blocks, which
 * before a tool is a refusal. Each run is logged in `hooks` as `{ event,
 * answer, runs }`. Claude Code's own `defer` is not taken: an interactive run
 * treats it as no answer.
 */
function runHook(event, fields = {}) {
  const toolName = fields.tool_name ?? ''
  const hooks = (hookCommands[event] ?? []).filter(
    ({ matcher }) => matcher === '' || matcher === '*' || new RegExp(`^(?:${matcher})$`).test(toolName)
  )
  if (hooks.length === 0) return 'none'
  const input = JSON.stringify({
    session_id: sessionId,
    transcript_path: transcriptFile,
    cwd,
    permission_mode: mode,
    hook_event_name: event,
    ...fields
  })
  let decided = 'none'
  for (const { command } of hooks) {
    let answer = 'none'
    const ran =
      hookShell === null
        ? { error: new Error('no bash to run hooks with') }
        : spawnSync(hookShell, ['-c', command], {
            input,
            encoding: 'utf8',
            env: { ...process.env, CLAUDE_PID: String(process.pid) },
            windowsHide: true
          })
    if (ran.error === undefined && ran.status === 2) answer = 'deny'
    if (ran.error === undefined && ran.status === 0 && event === 'PreToolUse') {
      try {
        const word = JSON.parse((ran.stdout ?? '').trim() || 'null')?.hookSpecificOutput?.permissionDecision
        if (['allow', 'ask', 'deny'].includes(word)) answer = word
      } catch {
        // Not an answer.
      }
    }
    log.hooks.push({ event, answer, runs: [hookEnd(ran)] })
    // The most restrictive answer of every hook that ran wins.
    const order = ['none', 'allow', 'ask', 'deny']
    if (order.indexOf(answer) > order.indexOf(decided)) decided = answer
  }
  saveLog()
  return decided
}

/** The permission rules of `effect` the settings and the flags give. */
function claudeRules(effect) {
  const flagged = effect === 'deny' ? log.disallowedTools : log.allowedTools
  const set = []
  for (const { value } of log.settings) {
    const rules = value?.permissions?.[effect]
    if (Array.isArray(rules)) set.push(...rules.filter((rule) => typeof rule === 'string'))
  }
  return [...set, ...flagged]
}

/** Whether Claude Code's rule `rule` names the tool `tool` with `input`. */
function ruleNames(rule, tool, input) {
  const call = /^([A-Za-z]+)(?:\((.*)\))?$/.exec(rule.trim())
  if (call === null) return false
  const [, name, argument] = call
  const edits = ['Edit', 'Write', 'MultiEdit', 'NotebookEdit']
  const sameTool = name === tool || (edits.includes(name) && edits.includes(tool))
  if (!sameTool) return false
  if (argument === undefined || argument === '**') return true
  if (tool === 'Bash') {
    const prefix = argument.endsWith(':*') ? argument.slice(0, -2) : null
    const line = input.command.trim()
    return prefix === null ? line === argument : line === prefix || line.startsWith(`${prefix} `)
  }
  if (tool === 'WebFetch' && argument.startsWith('domain:')) {
    try {
      return new URL(input.url).hostname === argument.slice('domain:'.length)
    } catch {
      return false
    }
  }
  // NotebookEdit names its file `notebook_path`; Claude Code applies an
  // `Edit(<path>)` rule to it as to every tool that edits a file.
  const file = input.file_path ?? input.notebook_path
  if ((tool === 'Read' || edits.includes(tool)) && typeof file === 'string') {
    return pathRuleNames(argument, file)
  }
  return false
}

/** `path` in the POSIX form Claude Code matches path rules in: `C:\a` is `/c/a`. */
function posixPath(path) {
  const slashed = path.replace(/\\/g, '/')
  const drive = /^([A-Za-z]):\/?(.*)$/.exec(slashed)
  return drive === null ? slashed : `/${drive[1].toLowerCase()}/${drive[2]}`
}

/**
 * Whether the path rule `argument` names `path`, read as Claude Code reads
 * one: `//` begins an absolute path, `~/` the home folder, `/` the project
 * root (the working folder here), `./` the working folder, and a pattern
 * with no slash matches a file of that name in any folder below it.
 */
function pathRuleNames(argument, path) {
  const target = posixPath(resolve(cwd, path))
  const here = posixPath(cwd)
  const pattern = argument.startsWith('//')
    ? argument.slice(1)
    : argument.startsWith('~/')
      ? `${posixPath(homedir())}/${argument.slice(2)}`
      : argument.startsWith('/')
        ? `${here}${argument}`
        : argument.startsWith('./')
          ? `${here}/${argument.slice(2)}`
          : argument.includes('/')
            ? `${here}/${argument}`
            : `${here}/**/${argument}`
  const source = pattern
    .split(/(\*\*\/|\*\*|\*|\?)/)
    .map((part) =>
      part === '**/'
        ? '(?:.*/)?'
        : part === '**'
          ? '.*'
          : part === '*'
            ? '[^/]*'
            : part === '?'
              ? '[^/]'
              : part.replace(/[.+^${}()|[\]\\]/g, '\\$&')
    )
    .join('')
  return new RegExp(`^${source}$`).test(target)
}

/** Whether `path` is the working folder or inside it. */
function insideCwd(path) {
  const from = relative(cwd, resolve(cwd, path))
  return from === '' || (!from.startsWith('..') && !isAbsolute(from))
}

/**
 * What Claude Code does with a call its hooks gave no answer for, in its
 * mode, as measured: its classifier lets a command through in plan and auto
 * (the fake's classifier allows everything), reads in its working folder
 * pass, accept edits writes there, and anything else asks, which don't ask
 * refuses.
 */
function ownJudgement(tool, input) {
  if (claudeRules('allow').some((rule) => ruleNames(rule, tool, input))) {
    return mode === 'plan' && tool === 'Write' ? 'refused' : 'ran'
  }
  if (mode === 'bypassPermissions' || mode === 'auto') return 'ran'
  if (tool === 'Read' && insideCwd(input.file_path)) return 'ran'
  if (mode === 'dontAsk') return 'refused'
  if (mode === 'plan' && tool === 'Bash') return 'ran'
  if (mode === 'plan' && tool === 'Write') return 'refused'
  if (mode === 'acceptEdits' && tool === 'Write' && insideCwd(input.file_path)) return 'ran'
  return 'ask'
}

/**
 * What becomes of the tool call `tool` with `input`: its PreToolUse hooks
 * answer first, logged in `entry.answer`. A deny, from the hook or from a
 * deny rule (which a hook's allow never beats), refuses it; a hook's ask
 * shows the prompt, in every mode; a hook's allow runs it, except a write in
 * plan mode, which plan refuses whatever a hook says; no answer leaves it to
 * Claude Code's own rules and mode (`ownJudgement`).
 */
function decideTool(tool, input, entry) {
  const decided = runHook('PreToolUse', { tool_name: tool, tool_input: input })
  entry.answer = decided
  saveLog()
  if (decided === 'deny') return 'refused'
  if (claudeRules('deny').some((rule) => ruleNames(rule, tool, input))) return 'refused'
  if (decided === 'ask') return 'ask'
  if (decided === 'allow') return mode === 'plan' && tool === 'Write' ? 'refused' : 'ran'
  return ownJudgement(tool, input)
}

if (resume !== undefined) {
  const recorded = resume === null ? null : findTranscript(resume)
  if (recorded === null || !sameDir(recorded.cwd, cwd)) {
    fail(`No conversation found with session ID: ${String(resume)}`)
  }
  sessionId = resume
  log.sessionId = sessionId
  log.current = sessionId
}

let transcriptFile = transcriptOf(sessionId)

function findTranscript(id) {
  const root = join(configDir, 'projects')
  if (!existsSync(root)) return null
  for (const dir of readdirSync(root)) {
    const file = join(root, dir, `${id}.jsonl`)
    if (!existsSync(file)) continue
    const first = readFileSync(file, 'utf8').split('\n').find((line) => line.trim() !== '')
    try {
      return { file, cwd: JSON.parse(first ?? '{}').cwd ?? '' }
    } catch {
      return { file, cwd: '' }
    }
  }
  return null
}

/** Whether a background task runs, which the real CLI's status at rest says. */
let taskBehind = false
/** The tasks `/task` started that have not ended: their ids by name. */
const tasks = new Map()

/** The outputs of the shells among them, by id. Each stays open to its end, as a command that runs keeps it. */
const outputs = new Map()

/** Makes the file the background shell `id` writes to, empty as yet. */
function outputOf(id) {
  const path = join(dirname(transcriptFile), 'tasks', `${id}.output`)
  mkdirSync(dirname(path), { recursive: true })
  outputs.set(id, openSync(path, 'a'))
  return path
}

/** The registry record. The first one carries no status, as the real CLI's does. */
function setStatus(asked, waitingFor) {
  const status = asked === 'idle' && (taskBehind || tasks.size > 0) ? 'shell' : asked
  const record = {
    pid: process.pid,
    sessionId,
    cwd,
    startedAt,
    version: VERSION,
    entrypoint: 'cli',
    ...(name !== null ? { name } : {}),
    ...(status !== undefined ? { status, statusUpdatedAt: Date.now() } : {}),
    ...(waitingFor !== undefined ? { waitingFor } : {})
  }
  writeJsonAtomically(registryFile, record)
  if (asked === 'idle' && log.listening) holdReading(join(configDir, 'fake-hold-reading'))
}

/** The peer credential the real CLI keeps beside its record. Nothing may open it. */
function writeKey() {
  mkdirSync(dirname(keyFile), { recursive: true })
  writeFileSync(keyFile, JSON.stringify({ peerToken: `fake-peer-token-${String(process.pid)}`, procStartFt: '0' }))
}

const pictures = new PastedPictures()

/** A prompt's row: its text, and the pictures pasted into it as parts after it. One read during a turn is an attachment. */
function recordPrompt(text, { queued = false } = {}) {
  const timestamp = Date.now()
  mkdirSync(configDir, { recursive: true })
  appendFileSync(
    join(configDir, 'history.jsonl'),
    JSON.stringify({ display: text, pastedContents: {}, timestamp, project: cwd, sessionId }) + '\n'
  )
  const attached = pictures
    .in(text)
    .map(({ type, data }) => ({ type: 'image', source: { type: 'base64', media_type: type, data } }))
  const content = attached.length === 0 ? text : [{ type: 'text', text }, ...attached]
  if (queued) recordQueued(content)
  else recordRow('user', content)
  recordRow('assistant', [{ type: 'text', text: `You said: ${text}` }])
}

/** The row of a message the CLI took from its own queue during a turn. */
function recordQueued(prompt) {
  const row = {
    type: 'attachment',
    uuid: randomUUID(),
    sessionId,
    cwd,
    timestamp: new Date().toISOString(),
    attachment: { type: 'queued_command', prompt, commandMode: 'prompt', origin: { kind: 'human' }, source_uuid: randomUUID() }
  }
  mkdirSync(dirname(transcriptFile), { recursive: true })
  appendFileSync(transcriptFile, JSON.stringify(row) + '\n')
}

/** `/compact`: what the transcript says of a compaction. */
function compact() {
  const preTokens = using.tokens
  using.tokens = Math.round(preTokens / 10)
  const row = {
    type: 'system',
    subtype: 'compact_boundary',
    uuid: randomUUID(),
    sessionId,
    cwd,
    timestamp: new Date().toISOString(),
    content: 'Conversation compacted',
    compactMetadata: { trigger: 'manual', preTokens, postTokens: using.tokens }
  }
  mkdirSync(dirname(transcriptFile), { recursive: true })
  appendFileSync(transcriptFile, JSON.stringify(row) + '\n')
  answer('Compacted')
}

/** What each answer says of its model and of what its request read. */
const using = { model: 'claude-opus-5', tokens: 10 }

/**
 * One row of the conversation's transcript, as the CLI writes one. The row of
 * a tool's result holds what the tool answered in `toolUseResult` too.
 */
function recordRow(role, content, toolUseResult) {
  const answered = {
    model: using.model,
    usage: { input_tokens: using.tokens, output_tokens: 5, cache_creation_input_tokens: 0, cache_read_input_tokens: 0 }
  }
  const row = {
    type: role,
    uuid: randomUUID(),
    sessionId,
    cwd,
    timestamp: new Date().toISOString(),
    message: { role, content, ...(role === 'assistant' ? answered : {}) },
    ...(toolUseResult !== undefined ? { toolUseResult } : {})
  }
  mkdirSync(dirname(transcriptFile), { recursive: true })
  appendFileSync(transcriptFile, JSON.stringify(row) + '\n')
}

/** `/task`: a background task starts or ends, in the transcript alone. */
function task(line, verb, name) {
  const usage = () => answer('usage: /task <command|line|monitor|agent|write|end|stop> <name>')
  if (name === '') return usage()
  const call = (tool, input, result) => {
    const id = `toolu_${randomUUID()}`
    recordRow('assistant', [{ type: 'tool_use', id, name: tool, input }])
    recordRow('user', [{ type: 'tool_result', tool_use_id: id, content: 'Done.' }], result)
  }
  const id = randomUUID().slice(0, 8)
  const starts = {
    command: () =>
      call(
        'Bash',
        { command: `run ${name}`, description: name, run_in_background: true },
        { stdout: '', stderr: '', interrupted: false, backgroundTaskId: id, backgroundOutputPath: outputOf(id) }
      ),
    line: () =>
      call(
        'Bash',
        { command: name, run_in_background: true },
        { stdout: '', stderr: '', interrupted: false, backgroundTaskId: id, backgroundOutputPath: outputOf(id) }
      ),
    monitor: () =>
      call(
        'Monitor',
        { command: `watch ${name}`, description: name, timeout_ms: 3_600_000 },
        { taskId: id, timeoutMs: 3_600_000, persistent: false }
      ),
    agent: () =>
      call(
        'Agent',
        { description: name, prompt: name, run_in_background: true },
        { isAsync: true, status: 'async_launched', agentId: id, description: name, prompt: name }
      )
  }
  const ends = {
    end: (ended) => {
      const content =
        `<task-notification>\n<task-id>${ended}</task-id>\n<status>completed</status>\n` +
        `<summary>${name} completed</summary>\n</task-notification>`
      const row = { type: 'queue-operation', operation: 'enqueue', timestamp: new Date().toISOString(), sessionId, content }
      appendFileSync(transcriptFile, JSON.stringify(row) + '\n')
    },
    stop: (ended) => call('TaskStop', { task_id: ended }, { message: 'Stopped', task_id: ended, task_type: 'local_bash' })
  }
  if (verb === 'write') {
    const output = [...outputs.values()].at(-1)
    if (output === undefined) return usage()
    writeSync(output, `${name}\n`)
    return answer('Done.')
  }
  const known = tasks.get(name)
  if (!Object.hasOwn(starts, verb) && !(Object.hasOwn(ends, verb) && known !== undefined)) return usage()
  setStatus('busy')
  recordRow('user', line)
  if (known !== undefined && Object.hasOwn(ends, verb)) {
    ends[verb](known)
    if (outputs.has(known)) closeSync(outputs.get(known))
    outputs.delete(known)
    tasks.delete(name)
  } else {
    starts[verb]()
    tasks.set(name, id)
  }
  setStatus('idle')
  answer('Done.')
}

/** The to-dos `/todo` made: the id of each is its place, from 1. */
let todosMade = 0

/** `/todo <text>`: the last to-do is done and one named `text` is begun. */
function todo(line, text) {
  if (text === '') return answer('usage: /todo <text>')
  const call = (name, input, result) => {
    const id = `toolu_${randomUUID()}`
    recordRow('assistant', [{ type: 'tool_use', id, name, input }])
    recordRow('user', [{ type: 'tool_result', tool_use_id: id, content: 'Done.' }], result)
  }
  const update = (taskId, status) =>
    call('TaskUpdate', { taskId, status }, { success: true, taskId, updatedFields: ['status'] })
  setStatus('busy')
  recordRow('user', line)
  if (todosMade > 0) update(String(todosMade), 'completed')
  todosMade += 1
  const id = String(todosMade)
  call('TaskCreate', { subject: text, description: text }, { task: { id, subject: text } })
  update(id, 'in_progress')
  setStatus('idle')
  answer('Done.')
}

/**
 * The script for `node -e` that `/serve` runs: an HTTP server on 127.0.0.1
 * at `port` (any free one for 0) that answers a GET with a line naming the
 * request, as an HTML page the way a dev server serves one (a browser shows
 * it rather than downloading it), and a POST with its body, byte for byte. It prints
 * `listening <port>` once it listens, and exits with the test that owns it.
 */
function serveScript(port) {
  return (
    `${childScript(configDir)};` +
    `const server = require('node:http').createServer((req, res) => {` +
    `  const body = [];` +
    `  req.on('data', (chunk) => body.push(chunk));` +
    `  req.on('end', () => {` +
    `    res.setHeader('content-type', req.method === 'POST' ? 'application/octet-stream' : 'text/html; charset=utf-8');` +
    `    res.end(req.method === 'POST' ? Buffer.concat(body) : 'fake dev server: ' + req.method + ' ' + req.url);` +
    `  });` +
    `});` +
    `server.listen(${String(port)}, '127.0.0.1', () => process.stdout.write('listening ' + server.address().port + '\\n'));`
  )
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
  rmSync(registryFile, { force: true })
  rmSync(keyFile, { force: true })
  for (const child of children) child.kill()
  process.exit(code)
}

// ---------------------------------------------------------------------------
// The screen
// ---------------------------------------------------------------------------

let buffer = ''
let asking = false
/** What a y or n answers for an `/act` call held at its prompt, or null. */
let pendingQuestion = null
let lastInterrupt = 0
/** Turns in progress: `/busy` and a foreground MCP call each hold one. */
let working = 0
/** The `/busy` turns in progress, oldest first: `{ held, timer }`. */
const runningTurns = []
/** Lines typed while a `/busy` turn ran, to be taken as the next turns. */
const queuedLines = []
/** Results waiting for the session to be idle, to be taken as new turns. */
const waitingTurns = []

const drawPrompt = () => out(`\r\x1b[2K> ${buffer.replaceAll('\n', '\r\n  ')}`)

/** Ends a `/busy` turn, answers `text`, and takes what waited for it. */
function endTurn(turn, text) {
  const at = runningTurns.indexOf(turn)
  if (at < 0) return
  runningTurns.splice(at, 1)
  if (turn.timer !== null) clearTimeout(turn.timer)
  working -= 1
  setStatus(working === 0 ? 'idle' : 'busy')
  answer(text)
  drainTurns()
  drainQueue()
}

/** Takes the lines typed during a turn as turns, one at a time, once idle. */
function drainQueue() {
  while (queuedLines.length > 0 && !asking && working === 0) run(queuedLines.shift())
}

/** Ctrl+X Ctrl+S in a turn: what is queued is read now, and the turn goes on. With nothing queued it does nothing. */
function readQueuedNow() {
  if (working === 0) return
  for (const line of queuedLines.splice(0)) {
    log.joined.push(line)
    log.prompts.push(line)
    saveLog()
    recordPrompt(line, { queued: true })
    answer(`You said: ${line}`)
  }
}

function answer(text) {
  out(`\r\n${text}\r\n\r\n`)
  drawPrompt()
}

/**
 * Takes `text` as a new turn, as the real CLI hands a session the result of
 * something it moved to the background: now when the session is idle, else when
 * the turn in progress ends.
 */
function takeAsTurn(kind, text) {
  waitingTurns.push({ kind, text })
  drainTurns()
}

function drainTurns() {
  while (waitingTurns.length > 0 && !asking && working === 0) {
    const turn = waitingTurns.shift()
    log.turns.push(turn)
    saveLog()
    setStatus('busy')
    recordPrompt(turn.text)
    setStatus('idle')
    answer(`You said: ${turn.text}`)
  }
}

/** What an MCP call is moved to the background after. */
const AUTO_BACKGROUND_MS = Number(process.env.CLAUDE_CODE_MCP_AUTO_BACKGROUND_MS) || 120000

/** The MCP revision that carries tasks, and the extension that names them. */
const TASKS_REVISION = '2026-07-28'
const TASKS_EXTENSION = 'io.modelcontextprotocol/tasks'

/** The request metadata of a call at 2026-07-28, declaring the tasks extension. */
function tasksMeta() {
  return {
    'io.modelcontextprotocol/protocolVersion': TASKS_REVISION,
    'io.modelcontextprotocol/clientCapabilities': { extensions: { [TASKS_EXTENSION]: {} } },
    'io.modelcontextprotocol/clientInfo': { name: 'claude-code', version: VERSION }
  }
}

/** The headers a request of `method` about `name` carries at 2026-07-28. */
function tasksHeaders(method, name) {
  return { 'mcp-protocol-version': TASKS_REVISION, 'mcp-method': method, 'mcp-name': name }
}

/**
 * Calls tool `tool` of the MCP server `server` it loaded, with `args`, over
 * streamable HTTP, and resolves to `{ text, isError }`, or `{ task }` when the
 * server answered with a task. Progress notifications the server sends on the
 * call's token are counted in `entry.progress`.
 */
async function callMcpTool(server, tool, args, entry) {
  const config = log.mcpServers[server]
  if (config === undefined || typeof config.url !== 'string') {
    return { text: `No MCP server named ${server}.`, isError: true }
  }
  return callTool(config.url, config.headers ?? {}, tool, args, entry, { tasks: OFFERS_TASKS })
}

/**
 * POSTs the JSON-RPC request `body` to `url` with `headers`, reads the reply
 * whether it is JSON or a stream, and resolves to its messages, or to
 * `{ failed }` saying why there are none. Progress notifications are counted
 * in `entry.progress` as they arrive.
 */
async function post(url, headers, body, entry) {
  const response = await fetch(url, {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      accept: 'application/json, text/event-stream',
      ...headers
    },
    body: JSON.stringify(body)
  })
  const messages = []
  const take = (text) => {
    for (const block of text.split(/\r?\n\r?\n/)) {
      const data = block
        .split(/\r?\n/)
        .filter((line) => line.startsWith('data:'))
        .map((line) => line.slice('data:'.length).trim())
        .join('')
      if (data === '') continue
      try {
        const message = JSON.parse(data)
        if (message.method === 'notifications/progress') {
          entry.progress += 1
          saveLog()
        } else {
          messages.push(message)
        }
      } catch {
        // A line that is not a message is not one.
      }
    }
  }
  if ((response.headers.get('content-type') ?? '').includes('text/event-stream')) {
    // Events are taken as they arrive, so progress is counted while the call is out.
    const decoder = new TextDecoder()
    let pending = ''
    for await (const chunk of response.body) {
      pending += decoder.decode(chunk, { stream: true })
      const end = pending.lastIndexOf('\n\n')
      if (end >= 0) {
        take(pending.slice(0, end + 2))
        pending = pending.slice(end + 2)
      }
    }
    take(pending)
  } else {
    const text = await response.text()
    try {
      messages.push(JSON.parse(text))
    } catch {
      return { failed: `The server answered ${String(response.status)}.` }
    }
  }
  return { messages }
}

/**
 * Calls `tool` at `url` with a JSON-RPC tools/call and `headers`, and resolves
 * to `{ text, isError }`. With `tasks` the call is made at 2026-07-28 declaring
 * the tasks extension, as the CLI does from 2.1.304, and a server that answers
 * with a task gives `{ task }` instead: its CreateTaskResult.
 */
async function callTool(url, headers, tool, args, entry, { tasks = false } = {}) {
  const token = `fake-${String(process.pid)}-${String(log.mcpCalls.length + log.reports.length)}`
  const sent = await post(
    url,
    tasks ? { ...headers, ...tasksHeaders('tools/call', tool) } : headers,
    {
      jsonrpc: '2.0',
      id: 1,
      method: 'tools/call',
      params: {
        name: tool,
        arguments: args,
        _meta: tasks ? { progressToken: token, ...tasksMeta() } : { progressToken: token }
      }
    },
    entry
  )
  if (sent.failed !== undefined) return { text: sent.failed, isError: true }
  const answered = sent.messages.find((message) => message.id === 1)
  if (answered === undefined) return { text: 'The server answered nothing.', isError: true }
  if (answered.error !== undefined) return { text: String(answered.error.message), isError: true }
  if (tasks && answered.result?.resultType === 'task') return { task: answered.result }
  const blocks = answered.result?.content ?? []
  return { text: blocks.map((block) => block.text ?? '').join('\n'), isError: answered.result?.isError === true }
}

/**
 * Polls task `created` of `server` with tasks/get, at the interval the server
 * asked for, until it ends, and resolves to `{ text, isError }` as a call that
 * ended does: the completed result, or a failed call's report. The task's id,
 * last status and the polls made are kept in `entry`.
 */
async function pollTask(server, created, entry) {
  const config = log.mcpServers[server]
  const id = created.taskId
  entry.taskId = id
  entry.taskStatus = created.status
  saveLog()
  for (;;) {
    await new Promise((resolve) => setTimeout(resolve, Number(created.pollIntervalMs) || 1000))
    entry.polls += 1
    const sent = await post(
      config.url,
      { ...(config.headers ?? {}), ...tasksHeaders('tasks/get', id) },
      { jsonrpc: '2.0', id: 1, method: 'tasks/get', params: { taskId: id, _meta: tasksMeta() } },
      entry
    )
    const answered = sent.failed === undefined ? sent.messages.find((message) => message.id === 1) : undefined
    if (answered === undefined || answered.error !== undefined) {
      // A task the server does not know is a call that failed.
      entry.taskStatus = 'not found'
      saveLog()
      return { text: answered?.error?.message ?? sent.failed ?? 'The server answered nothing.', isError: true }
    }
    const task = answered.result
    entry.taskStatus = task.status
    saveLog()
    if (task.status === 'completed') {
      const blocks = task.result?.content ?? []
      return {
        text: blocks.map((block) => block.text ?? '').join('\n'),
        isError: task.result?.isError === true
      }
    }
    if (task.status === 'failed' || task.status === 'cancelled') {
      return { text: task.statusMessage ?? `The task ${task.status}.`, isError: true }
    }
  }
}

/** `/mcp`: a call that holds the session busy until it answers or is moved. */
async function mcpCommand(server, tool, argumentsText) {
  let args = {}
  if (argumentsText !== '') {
    try {
      args = JSON.parse(argumentsText)
    } catch {
      return answer(`mcp: the arguments are not JSON: ${argumentsText}`)
    }
  }
  const entry = {
    server,
    tool,
    arguments: args,
    backgrounded: false,
    progress: 0,
    taskId: null,
    taskStatus: null,
    polls: 0,
    isError: null,
    text: null
  }
  log.mcpCalls.push(entry)
  working += 1
  setStatus('busy')
  saveLog()
  let moved = false
  const background = () => {
    moved = true
    entry.backgrounded = true
    working -= 1
    setStatus('idle')
    saveLog()
  }
  const timer = setTimeout(() => {
    background()
    answer(`${tool} is running in the background`)
    drainTurns()
  }, AUTO_BACKGROUND_MS)
  let result
  try {
    result = await callMcpTool(server, tool, args, entry)
    if (result.task !== undefined) {
      // A task is a call moved to the background at once: the session is idle
      // while the fake polls it, and its result is a turn once it completes.
      clearTimeout(timer)
      if (!moved) {
        background()
        answer(`${tool} is running as a task`)
        drainTurns()
      }
      result = await pollTask(server, result.task, entry)
    }
  } catch (error) {
    result = { text: `The call failed: ${String(error.message)}`, isError: true }
  }
  clearTimeout(timer)
  entry.text = result.text
  entry.isError = result.isError
  saveLog()
  if (moved) {
    return takeAsTurn('mcp', `${tool} ${result.isError && entry.taskId !== null ? 'failed' : 'finished'}: ${result.text}`)
  }
  working -= 1
  setStatus('idle')
  answer(`${result.isError ? 'error' : 'ok'} ${result.text}`)
  drainTurns()
}

/**
 * `/report`: a call to `agents_report` on the session's floti-agents family,
 * made with the address and token the host gave its environment. It holds the
 * session busy until it answers.
 */
async function reportCommand(state, text) {
  const entry = { state, text, isError: null, answer: null, progress: 0 }
  log.reports.push(entry)
  const url = process.env.FLOTI_AGENT_URL ?? ''
  const token = process.env.FLOTI_AGENT_TOKEN ?? ''
  if (url === '' || token === '') {
    entry.isError = true
    entry.answer = 'FLOTI_AGENT_URL and FLOTI_AGENT_TOKEN are not set'
    saveLog()
    return answer(`report: ${entry.answer}`)
  }
  working += 1
  setStatus('busy')
  saveLog()
  let result
  try {
    result = await callTool(url, { authorization: `Bearer ${token}` }, 'agents_report', { state, text }, entry)
  } catch (error) {
    result = { text: `The call failed: ${String(error.message)}`, isError: true }
  }
  entry.isError = result.isError
  entry.answer = result.text
  saveLog()
  working -= 1
  setStatus(working === 0 ? 'idle' : 'busy')
  answer(`${result.isError ? 'error' : 'ok'} ${result.text}`)
  drainTurns()
}

/** `/bg`: a shell command whose output comes back as a new turn. */
function backgroundCommand(command) {
  const entry = { command, stdout: '', stderr: '', code: null }
  log.background.push(entry)
  saveLog()
  const child = spawn(command, { shell: true, stdio: ['ignore', 'pipe', 'pipe'] })
  children.push(child)
  child.stdout.setEncoding('utf8')
  child.stderr.setEncoding('utf8')
  child.stdout.on('data', (chunk) => {
    entry.stdout += chunk
  })
  child.stderr.on('data', (chunk) => {
    entry.stderr += chunk
  })
  let finished = false
  const finish = (code) => {
    if (finished) return
    finished = true
    entry.code = code
    saveLog()
    takeAsTurn('background', `Background command finished (exit ${String(code)}): ${entry.stdout.trim()}`)
  }
  child.on('error', (error) => {
    entry.stderr += String(error.message)
    finish(-1)
  })
  child.on('close', (code) => finish(code ?? -1))
  answer(`running in the background: ${command}`)
}

/**
 * A line the user submitted with `key`: taken at once, or queued behind a
 * turn in progress as the real CLI queues it. `/idle` is how a test ends a
 * held turn, and `/crash` how one crashes the CLI in the middle of it, so
 * neither is ever queued.
 */
function submit(line, key) {
  log.received.push(line)
  log.submitKeys.push(key)
  if (runningTurns.length > 0 && !/^\/(idle|crash)\b/.test(line.trim())) {
    queuedLines.push(line)
    log.queued.push(line)
    saveLog()
    return
  }
  saveLog()
  run(line)
}

/** Takes `line` as a command or a prompt. */
function run(line) {
  const [command, arg] = line.trim().split(/\s+/, 2)

  if (command === '/exit') return exit(0)
  if (command === '/crash') return exit(crashCode(arg))
  if (command === '/clear') {
    sessionId = randomUUID()
    transcriptFile = transcriptOf(sessionId)
    log.current = sessionId
    saveLog()
    setStatus('idle')
    return answer('(no content)')
  }
  if (command === '/wait') {
    asking = true
    const request = (tool) => runHook('PermissionRequest', { tool_name: 'Bash', tool_input: { command: tool } })
    if (arg === 'two') {
      request('fake tool')
      request('other tool')
      // The next is drawn as the one before it closes, its record unmoved.
      pendingQuestion = () => {
        asking = true
        out('\r\nAllow fake tool? (y/n)')
      }
    }
    setStatus('waiting', 'permission prompt')
    if (arg === undefined) request('fake tool')
    out(`\r\nAllow ${arg === 'two' ? 'other' : 'fake'} tool? (y/n)`)
    return
  }
  if (command === '/act') return act(line.trim().slice('/act'.length).trim())
  if (command === '/uses') {
    using.tokens = Number(arg)
    using.model = line.trim().split(/\s+/)[2] ?? using.model
    recordPrompt(line)
    return answer(`You said: ${line}`)
  }
  if (command === '/compact') return compact()
  if (command === '/todo') return todo(line.trim(), line.trim().slice('/todo'.length).trim())
  if (command === '/task') {
    const [, verb, ...words] = line.trim().split(/\s+/)
    return task(line.trim(), verb, words.join(' '))
  }
  if (command === '/busy') {
    working += 1
    setStatus('busy')
    const turn = { held: arg === 'hold', timer: null }
    runningTurns.push(turn)
    if (!turn.held) turn.timer = setTimeout(() => endTurn(turn, 'Done.'), Number(arg) || 1000)
    return
  }
  if (command === '/idle') {
    const turn = runningTurns.find((running) => running.held)
    if (turn === undefined) return answer('no turn is held')
    const said = line.trim().slice('/idle'.length).trim()
    if (said !== '') recordRow('assistant', [{ type: 'text', text: said }])
    endTurn(turn, said || 'Done.')
    return
  }
  if (command === '/mcp') {
    const typed = /^\/mcp\s+(\S+)\s+(\S+)\s*([\s\S]*)$/.exec(line.trim())
    if (typed === null) return answer('usage: /mcp <server> <tool> [json arguments]')
    void mcpCommand(typed[1], typed[2], typed[3])
    return
  }
  if (command === '/report') {
    const typed = /^\/report\s+(\S+)\s+([\s\S]+)$/.exec(line.trim())
    if (typed === null) return answer('usage: /report <done|stuck|note> <text>')
    void reportCommand(typed[1], typed[2])
    return
  }
  if (command === '/bg') {
    const typed = line.trim().slice('/bg'.length).trim()
    if (typed === '') return answer('usage: /bg <command>')
    return backgroundCommand(typed)
  }
  if (command === '/behind') {
    setStatus('busy')
    taskBehind = true
    setStatus('idle')
    return answer('a task runs in the background')
  }
  if (command === '/links') {
    // The real CLI's rule, from `supports-hyperlinks`: a non-empty value other
    // than 0 turns them on.
    const forced = process.env.FORCE_HYPERLINK ?? ''
    const hyperlinks = forced !== '' && Number.parseInt(forced, 10) !== 0
    const docs = 'https://example.test/docs'
    // SGR mouse reports (1000, 1006) and focus reports (1004).
    out('\x1b[?1000h\x1b[?1006h\x1b[?1004h')
    out(`\r\n${hyperlinks ? `\x1b]8;;${docs}\x1b\\Read the docs\x1b]8;;\x1b\\` : `Read the docs (${docs})`}`)
    return answer('Or see https://example.test/bare for more.')
  }
  if (command === '/child') {
    const child = spawn(process.execPath, ['-e', childScript(configDir)], { stdio: 'ignore' })
    children.push(child)
    return answer(`child ${String(child.pid)}`)
  }
  if (command === '/serve') {
    const child = spawn(process.execPath, ['-e', serveScript(Number(arg) || 0)], {
      stdio: ['ignore', 'pipe', 'ignore']
    })
    children.push(child)
    let said = ''
    child.stdout.setEncoding('utf8')
    child.stdout.on('data', (chunk) => {
      said += chunk
      const port = /^listening (\d+)\n/.exec(said)
      if (port !== null) {
        child.stdout.removeAllListeners('data')
        answer(`serving ${port[1]}`)
      }
    })
    return
  }
  if (command === '/shell') {
    const typed = line.trim().slice('/shell'.length).trim()
    runShell(typed, log, saveLog, (ran) => answer(`shell ${String(ran.code)}`))
    return
  }
  if (command === '/full-screen') {
    const [step, count] = line.trim().split(/\s+/).slice(1).map(Number)
    fullScreen = openFullScreen({
      step: step || 3,
      count: count || 500,
      onLeave: () => {
        fullScreen = null
        drawPrompt()
      }
    })
    return
  }
  if (command === '/flood') {
    const lines = Number(arg) || 1000
    const all = []
    for (let n = 0; n < lines; n += 1) all.push(`flood ${String(n).padStart(6, '0')} ${'.'.repeat(50)}\r\n`)
    out(all.join(''))
    return answer('flood done')
  }
  if (line.trim() === '') return drawPrompt()

  log.prompts.push(line)
  saveLog()
  setStatus('busy')
  recordPrompt(line)
  setStatus('idle')
  answer(`You said: ${line}`)
}

/**
 * `/act <kind> <target>`: one of its own tools as its model would call it, as
 * a turn. `read <path>` is Read, `write <path>` Write, `edit <path>` Edit of
 * what `write` wrote, or `write <path> :: <text>` and `edit <path> :: <old> ==>
 * <new>` with `\n` for each line's end, `notebook <path>`
 * NotebookEdit, `run <command line>` Bash and `fetch <url>` WebFetch. Its hooks and rules decide
 * (`decideTool`): carried out, a write writes the file, and a read, a run
 * and a fetch are recorded and reach nothing; refused, it answers
 * `Refused.`; asked, its prompt holds as `/wait`'s does and y carries it
 * out. Each is logged in `actions` as `{ kind, target, answer, outcome, asked }`,
 * and kept in the transcript as the prompt, the call and its result.
 */
function act(rest) {
  const space = rest.indexOf(' ')
  const kind = space < 0 ? rest : rest.slice(0, space)
  const [target, said] = (space < 0 ? '' : rest.slice(space + 1).trim()).split(' :: ')
  const [was, now] = (said ?? `written by ${BACKEND} ==> edited by ${BACKEND}`).replaceAll('\\n', '\n').split(' ==> ')
  const calls = {
    read: ['Read', { file_path: resolve(cwd, target) }],
    write: ['Write', { file_path: resolve(cwd, target), content: `${said === undefined ? `written by ${BACKEND}` : was}\n` }],
    edit: [
      'Edit',
      {
        file_path: resolve(cwd, target),
        old_string: was,
        new_string: now ?? '',
        replace_all: false
      }
    ],
    notebook: [
      'NotebookEdit',
      { notebook_path: resolve(cwd, target), new_source: `written by ${BACKEND}\n` }
    ],
    run: ['Bash', { command: target, description: `Run ${target}` }],
    fetch: ['WebFetch', { url: target, prompt: 'Read the page' }]
  }
  const call = calls[kind]
  if (call === undefined || target === '') return answer('usage: /act read|write|edit|notebook|run|fetch <target>')
  const [tool, input] = call
  const entry = { kind, target, answer: null, outcome: null, asked: false }
  log.actions.push(entry)
  working += 1
  setStatus('busy')
  saveLog()
  runHook('UserPromptSubmit', { prompt: `/act ${rest}` })
  const callId = `toolu_${randomUUID()}`
  recordRow('user', `/act ${rest}`)
  recordRow('assistant', [{ type: 'tool_use', id: callId, name: tool, input }])
  const finish = (outcome) => {
    entry.outcome = outcome
    const carried = outcome === 'ran' || outcome === 'allowed'
    let result = carried ? {} : 'Error: Refused.'
    if (carried && (kind === 'write' || kind === 'edit')) result = changeFile(kind, input)
    if (carried && kind === 'notebook') writeFileSync(input.notebook_path, input.new_source)
    if (carried) runHook('PostToolUse', { tool_name: tool, tool_input: input, tool_response: {} })
    recordRow('user', [
      { type: 'tool_result', tool_use_id: callId, content: carried ? 'Done.' : 'Refused.', is_error: !carried }
    ], result)
    runHook('Stop', { stop_hook_active: false })
    working -= 1
    setStatus(working === 0 ? 'idle' : 'busy')
    saveLog()
    answer(carried ? 'Done.' : 'Refused.')
    drainTurns()
    drainQueue()
  }
  const decided = decideTool(tool, input, entry)
  if (decided !== 'ask') return finish(decided)
  entry.asked = true
  saveLog()
  asking = true
  pendingQuestion = (yes) => finish(yes ? 'allowed' : 'declined')
  setStatus('waiting', 'permission prompt')
  runHook('PermissionRequest', { tool_name: tool, tool_input: input })
  out(`\r\nAllow ${tool}? (y/n)`)
}

/**
 * Carries out the Write or Edit `input`, and answers what the CLI records of
 * it: the lines changed, or for a file it creates its content and no patch.
 */
function changeFile(kind, input) {
  const { file_path: filePath } = input
  const originalFile = existsSync(filePath) ? readFileSync(filePath, 'utf8') : null
  const content = kind === 'write' ? input.content : (originalFile ?? '').replace(input.old_string, input.new_string)
  writeFileSync(filePath, content)
  const structuredPatch = originalFile === null ? [] : [patchOf(originalFile.trimEnd().split('\n'), content.trimEnd().split('\n'))]
  const same = { filePath, structuredPatch, originalFile, userModified: false }
  return kind === 'write'
    ? { type: originalFile === null ? 'create' : 'update', content, ...same }
    : { oldString: input.old_string, newString: input.new_string, replaceAll: false, ...same }
}

/** The one hunk that leads from the lines `was` to `now`, with up to three lines round it. */
function patchOf(was, now) {
  const shorter = Math.min(was.length, now.length)
  let before = 0
  while (before < shorter && was[before] === now[before]) before += 1
  let after = 0
  while (after < shorter - before && was.at(-1 - after) === now.at(-1 - after)) after += 1
  const from = Math.max(0, before - 3)
  const under = was.slice(was.length - after, was.length - after + 3)
  const [out, into] = [was.slice(before, was.length - after), now.slice(before, now.length - after)]
  const round = before - from + under.length
  return {
    oldStart: from + 1,
    oldLines: round + out.length,
    newStart: from + 1,
    newLines: round + into.length,
    lines: [
      ...was.slice(from, before).map((line) => ` ${line}`),
      ...out.map((line) => `-${line}`),
      ...into.map((line) => `+${line}`),
      ...under.map((line) => ` ${line}`)
    ]
  }
}

/** Escape, Claude Code's stop key: no to its prompt, or the end of the oldest turn in progress. */
function onStop() {
  if (asking) return onKey('\x1b')
  if (runningTurns.length === 0) return
  log.interrupts += 1
  saveLog()
  endTurn(runningTurns[0], 'Interrupted.')
}

/**
 * A paste: one block into the prompt, newlines and all, submitting nothing.
 * One that is a picture's path alone attaches the picture.
 */
function onPaste(text, withSubmit) {
  log.pastes.push({ text, withSubmit })
  saveLog()
  if (asking) return
  const tag = withSubmit ? null : pictures.take(text)
  if (tag !== null) {
    buffer += tag
    return drawPrompt()
  }
  // A submit key that came with the paste is part of it, as a line break.
  buffer += withSubmit ? `${text}\n` : text
  drawPrompt()
}

/** Whether the last key was Ctrl+X, the first of a chord. */
let chord = false

function onKey(key) {
  const chorded = chord
  chord = key === '\x18'
  if (asking) {
    if (!['y', 'n', '\r', '\x1b'].includes(key)) return
    const yes = key === 'y' || key === '\r'
    asking = false
    log.answers.push(key)
    saveLog()
    if (pendingQuestion !== null) {
      const answered = pendingQuestion
      pendingQuestion = null
      return answered(yes)
    }
    setStatus('idle')
    answer(yes ? 'Allowed.' : 'Denied.')
    drainTurns()
    return drainQueue()
  }
  if (key === '\x03') {
    if (buffer !== '') {
      buffer = ''
      return drawPrompt()
    }
    if (Date.now() - lastInterrupt < 2000) return exit(0)
    lastInterrupt = Date.now()
    return out('\r\n  Press Ctrl-C again to exit\r\n> ')
  }
  if (key === '\x04' && buffer === '') return exit(0)
  if (key === '\x13' && chorded) return readQueuedNow()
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
// The test that owns this run is gone (crashed or killed), so nothing will
// end it: it ends itself, as closing it would.
watchOwner(configDir, () => exit(0))
process.stdout.on('resize', () => {
  log.resized.push({ cols: process.stdout.columns, rows: process.stdout.rows })
  saveLog()
})

/**
 * The real CLI's folder-trust dialog, which it shows before it writes its
 * record or takes a turn: drawn when the working folder holds a
 * `fake-untrusted` file, and answered with Enter (trust and go on) or Escape
 * (exit 1). `trustDialog` in the run log is true while it is drawn.
 */
async function askTrust() {
  log.trustDialog = true
  saveLog()
  out(`\x1b[2J\x1b[HDo you trust the files in this folder?\r\n\r\n  ${cwd}\r\n\r\n> 1. Yes, proceed\r\n  2. No, exit\r\n`)
  if (process.stdin.isTTY) process.stdin.setRawMode(true)
  process.stdin.setEncoding('utf8')
  const trusted = await new Promise((resolve) => {
    const onData = (chunk) => {
      const answer = chunk.includes('\r') ? true : chunk.includes('\x1b') ? false : null
      if (answer === null) return
      process.stdin.off('data', onData)
      resolve(answer)
    }
    process.stdin.on('data', onData)
  })
  if (!trusted) exit(1)
  log.trustDialog = false
}

if (isFile(join(cwd, 'fake-untrusted'))) await askTrust()

setStatus(undefined)
writeKey()
saveLog()
runHook('SessionStart', { source: resume !== undefined ? 'resume' : 'startup' })
out(
  `\x1b[2J\x1b[H* Claude Code v${VERSION} (fake)\r\n` +
    `  ${cwd}\r\n` +
    (resume !== undefined ? `  Resumed ${sessionId}\r\n` : '') +
    '\r\n  ? for shortcuts\r\n'
)
out(ENABLE_BRACKETED_PASTE)
drawPrompt()

/** How much longer getting ready to read takes: `<config>/fake-start-delay-ms`, or none. */
function startDelayMs() {
  try {
    return Number(readFileSync(join(configDir, 'fake-start-delay-ms'), 'utf8').trim()) || 0
  } catch {
    return 0
  }
}
/** What takes the keys while a full-screen program is open. */
let fullScreen = null
const startDelay = startDelayMs()
if (startDelay > 0) await new Promise((resolve) => setTimeout(resolve, startDelay))

if (process.stdin.isTTY) process.stdin.setRawMode(true)
process.stdin.setEncoding('utf8')
// Escape sequences (arrows, focus reports) are dropped whole. Mouse reports
// (`ESC [ <`) are logged first.
const input = new InputReader({
  submitKey: '\r',
  stopKey: '\x1b',
  onKey,
  onPaste,
  onStop,
  onSequence: (sequence) => {
    if (!sequence.startsWith('\x1b[<')) return
    log.mouse.push(sequence)
    saveLog()
  }
})
process.stdin.on('data', (chunk) => (fullScreen ?? input.feed.bind(input))(chunk))
process.stdin.on('end', () => exit(0))
log.listening = true
saveLog()
// Idle only now that what is typed is read, raw: a host sends at once.
setStatus('idle')
