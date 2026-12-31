/**
 * Floti's extension for Pi, given to one launch with `-e`.
 *
 * Every tool call is put to `floti hook pi`, which answers by the launch's
 * rules and mode; what the session is doing is reported through it too. It
 * fails closed: a hook that is missing, fails, or answers something else is a
 * question to the person, or a refusal in Don't ask.
 *
 * It gives Pi the models of this computer, as a provider of this launch alone,
 * and asks Floti for them at the address the launch names.
 *
 * What Pi says only here, how full its context is and its commands, it keeps
 * in `pi.json` in the launch folder for the host to read.
 *
 * It is told everything by its environment, and works without anything of Pi's:
 * the one thing it loads from Pi, for the mouse on Windows, it can do without.
 * Pi runs it as it is, so it holds only TypeScript that erases to JavaScript.
 */
import { spawn, type ChildProcessByStdio } from 'node:child_process'
import { existsSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import type { Readable, Writable } from 'node:stream'

/** How long the hook may take over one event before it counts as failed. */
const HOOK_DEADLINE_MS = 30_000

/** More than any answer of the hook's. */
const ANSWER_LIMIT = 64 * 1024

/** Pi's terminal library, by the name Pi gives its extensions. Not a literal: only Pi has it. */
const PI_TUI: string = '@earendil-works/pi-tui'

/** What a program writes to ask its terminal for the mouse. */
const ASKS_FOR_MOUSE = '\x1b[?1000h'

/** Marks an output already kept, as Pi loads its extensions again on /reload. */
const KEEPING = Symbol.for('floti.keeps-the-mouse')

/** How much of a call its dialog shows. */
const SHOWN_LIMIT = 4_000

/**
 * How long Pi waits on one of Floti's tools, in seconds. A held call reports
 * progress each minute, which starts the wait again; Pi's own limit is that
 * same minute.
 */
const TOOL_TIMEOUT_SECS = 600

/** The keys of a project's `.pi/settings.json` that load or name a program. */
const PROGRAM_SETTINGS = [
  'packages',
  'extensions',
  'npmCommand',
  'shellPath',
  'shellCommandPrefix',
  'externalEditor',
  'selfUpdateCommand'
]

// What is used of Pi's extension API (its `core/extensions/types.d.ts`).

interface PiEvent {
  type?: string
  cwd?: string
  kind?: string
  toolName?: string
  input?: unknown
}

interface PiCommand {
  name: string
  description?: string
  source: string
}

interface PiContext {
  cwd?: string
  getContextUsage?(): { tokens: number | null; contextWindow: number } | undefined
  hasUI?: boolean
  signal?: AbortSignal | undefined
  model?: { provider: string } | undefined
  sessionManager?: { getSessionId(): string; getSessionFile(): string | undefined }
  ui: {
    confirm(title: string, message: string, options?: { signal?: AbortSignal }): Promise<boolean>
    notify(message: string, type?: 'info' | 'warning' | 'error'): void
  }
}

interface PiTool {
  name: string
  /** What a tool that loads or calls other tools has, and no other. */
  reachesTools?: unknown
}

interface McpServer {
  url: string
  headers: Record<string, string>
  /**
   * `deferred`: the model finds the tools with Pi's own search. `codemode`: it
   * calls them from the scripts it gives Pi's tool of that name, which lists them.
   */
  exposure: 'direct' | 'deferred' | 'codemode'
  /** The tools whose exposure is not the server's. */
  toolExposure?: Record<string, 'direct'>
  /** What the server is for: a line of the model's, and what the search ranks its tools by. */
  description?: string
  timeout: number
}

export interface PiApi {
  on(event: string, handler: (event: PiEvent, ctx: PiContext) => unknown): void
  registerMcpServer(name: string, config: McpServer): void
  registerProvider(name: string, provider: Record<string, unknown>): void
  unregisterProvider(name: string): void
  getCommands(): PiCommand[]
  /** Pi refuses it while its extensions load. */
  getAllTools(): PiTool[]
}

/** How one run of the hook ended: what it printed and its code, or why there is neither. */
type Ran = { code: number | null; out: string } | { problem: string }

/** The provider of the local models, which nothing of the user's is called. */
const LOCAL = 'floti-local'

/** Marks the local models last heard of. */
const LISTED = Symbol.for('floti.local-models')

/** How long until the local models are asked for again where that failed. */
const ASK_AGAIN_MS = 30_000

/** The most tokens of one answer of a local model. */
const MOST_ANSWERED = 16 * 1024

/** Every thinking level Pi has. */
const LEVELS = ['off', 'minimal', 'low', 'medium', 'high', 'xhigh', 'max']

interface LocalModels {
  /** Asks for them, and hears of every change from then on. */
  follow(): void
  stop(): void
  /** Whether a turn runs, which keeps the models it began with. */
  busy(running: boolean): void
}

type Verdict = { answer: 'run' } | { answer: 'ask'; problem?: string } | { answer: 'refuse'; reason: string }

export default function floti(pi: PiApi): Promise<void> {
  const program = process.env.FLOTI_PI_HOOK ?? ''
  const dontAsk = process.env.FLOTI_PI_DONT_ASK === '1'
  const unattended = process.env.FLOTI_PI_UNATTENDED === '1'
  const families = process.env.FLOTI_PI_FAMILIES
  let exposure: McpServer['exposure'] = 'deferred'
  let missing = registerFamilies(pi, families, exposure)
  const local = localModels(pi, process.env.FLOTI_PI_LOCAL)

  /** Has Pi's model given the families the way it can use. */
  const suit = (ctx: PiContext): void => {
    const wanted = exposureFor(pi, ctx.model?.provider === LOCAL)
    if (wanted === exposure) return
    exposure = wanted
    missing = registerFamilies(pi, families, exposure)
  }

  const note = noteKeeper(pi, process.env.FLOTI_LAUNCH_DIR)

  let running = false
  let hooks: Promise<unknown> = Promise.resolve()
  let dialogs: Promise<unknown> = Promise.resolve()

  /** Runs the hook on `event`, after every run before it, so the last status written is the latest. */
  const hook = (event: PiEvent, ctx: PiContext, more: Record<string, unknown> = {}): Promise<Ran> => {
    const told = { event: event.type, pid: process.pid, cwd: ctx.cwd, ...conversation(ctx), ...more }
    const ran = hooks.then(() => runHook(program, told))
    hooks = ran
    return ran
  }

  /**
   * Asks the person in Pi's own dialog, one at a time. The hook is told of each
   * as it opens and closes, so that a client can be shown it: but not of one
   * that says what Floti could not check, which only the dialog shows.
   */
  const ask = (event: PiEvent, ctx: PiContext, problem?: string): Promise<boolean> => {
    const tell = (type: string): void => {
      if (problem === undefined) void hook({ type }, ctx, { toolName: event.toolName, input: event.input })
    }
    const asked = dialogs.then(async () => {
      tell('ask_start')
      try {
        return await ctx.ui.confirm(
          titleOf(event),
          messageOf(event, problem),
          ctx.signal ? { signal: ctx.signal } : {}
        )
      } finally {
        tell('ask_end')
      }
    })
    dialogs = asked.catch(() => undefined)
    return asked
  }

  pi.on('project_trust', (event, ctx) => ({
    trusted: unattended || runsNothing(event.cwd ?? ctx.cwd) ? 'yes' : 'undecided'
  }))

  pi.on('session_start', (event, ctx) => {
    void hook(event, ctx)
    note(ctx)
    local.follow()
    // Pi connects the servers after this.
    suit(ctx)
    if (missing.length > 0 && ctx.hasUI) {
      ctx.ui.notify(`Pi did not take these Floti tools: ${missing.join(', ')}`, 'warning')
    }
  })
  pi.on('agent_start', (event, ctx) => {
    running = true
    local.busy(running)
    void hook(event, ctx)
  })
  pi.on('agent_settled', (event, ctx) => {
    running = false
    local.busy(running)
    void hook(event, ctx)
    note(ctx)
    suit(ctx)
  })
  // A turn keeps the tools it began with.
  pi.on('model_select', (_event, ctx) => {
    note(ctx)
    if (!running) suit(ctx)
  })
  pi.on('ui_prompt_start', (event, ctx) => void hook(event, ctx, { kind: event.kind }))
  pi.on('ui_prompt_end', (event, ctx) => void hook(event, ctx, { running }))
  // Pi exits once this is done, so every report before it is out by then.
  pi.on('session_shutdown', async (event, ctx) => {
    local.stop()
    await hook(event, ctx)
  })

  // Where a message has joined the conversation, or what counts of it has
  // changed. Pi has not added one yet at its own `message_end`.
  for (const event of ['turn_end', 'session_compact', 'session_tree']) {
    pi.on(event, (_event, ctx) => note(ctx))
  }

  pi.on('tool_call', async (event, ctx) => {
    note(ctx)
    const ran = await hook(event, ctx, { toolName: event.toolName, input: event.input })
    const verdict = verdictOf(ran, dontAsk)
    if (verdict.answer === 'run') return undefined
    if (verdict.answer === 'refuse') return { block: true, reason: verdict.reason }
    if (!ctx.hasUI) {
      return { block: true, reason: 'Floti asks a person about this, and nobody is here to answer.' }
    }
    const yes = await ask(event, ctx, verdict.problem).catch(() => false)
    return yes === true ? undefined : { block: true, reason: 'It was not approved in Pi.' }
  })

  // Last, so all of the above is in place however long Pi's library takes.
  return keepMouse(process.platform, process.stdin, process.stdout, consoleInput)
}

/** What turns VT input on for this console, with Pi's own native helper. */
async function consoleInput(): Promise<() => void> {
  const tui = (await import(PI_TUI)) as { getNativeClipboard(): { enableVirtualTerminalInput(): unknown } }
  const helper = tui.getNativeClipboard()
  return () => void helper.enableVirtualTerminalInput()
}

/**
 * Windows' pseudoconsole drops a program's mouse modes unless its console input
 * has VT input on, and Pi asks for them before it turns that on, so it is turned
 * on just ahead of each write that asks.
 */
export async function keepMouse(
  platform: string,
  stdin: { isTTY?: boolean },
  stdout: { isTTY?: boolean; write: (...args: never[]) => unknown; [KEEPING]?: boolean },
  load: () => Promise<() => void>
): Promise<void> {
  if (platform !== 'win32' || !stdin.isTTY || !stdout.isTTY || stdout[KEEPING]) return
  let turnOn: () => void
  try {
    turnOn = await load()
  } catch {
    // A Pi without the helper keeps the wheel it has.
    return
  }
  stdout[KEEPING] = true
  const write = stdout.write
  stdout.write = function (this: unknown, ...args: never[]) {
    const [text] = args as unknown[]
    if (typeof text === 'string' && text.includes(ASKS_FOR_MOUSE)) {
      try {
        turnOn()
      } catch {
        // The write goes out either way.
      }
    }
    return write.apply(this, args)
  }
}

/**
 * Gives Pi the local models. The launch names the one it runs on, if any, as Pi
 * looks for that at once; the host is asked for the others once Pi runs, and
 * tells of every change. The one of the launch stays with them where it is on
 * this computer no more, so that Pi never takes another for it: the host
 * answers what it is asked.
 */
function localModels(pi: PiApi, given: string | undefined): LocalModels {
  const told = record(parsed(given ?? ''))
  const url = typeof told?.url === 'string' ? told.url : undefined
  const key = process.env.FLOTI_LOCAL_KEY
  if (url === undefined || !key) return { follow: () => undefined, stop: () => undefined, busy: () => undefined }

  const chosen = record(told?.model)
  // Pi loads its extensions again on /reload and /new, and looks for its model before they can ask.
  const kept = globalThis as { [LISTED]?: unknown[] }
  let running = false
  let registered = '[]'
  let following: AbortController | undefined

  const register = (): void => {
    if (running) return
    const all = [...(kept[LISTED] ?? [])]
    if (chosen !== undefined && !all.some((model) => record(model)?.id === chosen.id)) all.push(chosen)
    const models = all.flatMap((model) => localModel(record(model)))
    const text = JSON.stringify(models)
    if (text === registered) return
    try {
      if (models.length === 0) pi.unregisterProvider(LOCAL)
      else pi.registerProvider(LOCAL, { name: 'Local', baseUrl: url, api: 'openai-completions', apiKey: key, models })
      registered = text
    } catch {
      // Pi then says itself that it has no such model.
    }
  }

  const follow = async (signal: AbortSignal): Promise<void> => {
    let version = ''
    while (!signal.aborted) {
      try {
        const response = await fetch(`${url}/models${version === '' ? '' : `/after/${version}`}`, {
          headers: { Authorization: `Bearer ${key}` },
          signal
        })
        const list = record(parsed(await response.text()))
        if (response.ok && Array.isArray(list?.data) && typeof list.version === 'string') {
          version = list.version
          kept[LISTED] = list.data
          register()
          continue
        }
      } catch {
        // Asked again below.
      }
      await pause(ASK_AGAIN_MS, signal)
    }
  }

  register()
  return {
    follow: () => {
      following?.abort()
      following = new AbortController()
      void follow(following.signal)
    },
    stop: () => following?.abort(),
    busy: (now) => {
      running = now
      register()
    }
  }
}

/** Waits `ms`, or until `signal` says to stop, and keeps nothing running for it. */
function pause(ms: number, signal: AbortSignal): Promise<void> {
  return new Promise((resolve) => {
    const end = (): void => {
      clearTimeout(timer)
      signal.removeEventListener('abort', end)
      resolve()
    }
    const timer = setTimeout(end, ms)
    timer.unref?.()
    signal.addEventListener('abort', end)
    if (signal.aborted) end()
  })
}

/** One of the host's models as Pi is told of it, or nothing for what is none. */
function localModel(model: Record<string, unknown> | undefined): Record<string, unknown>[] {
  if (typeof model?.id !== 'string' || typeof model.context !== 'number') return []
  // Pi speaks one of the two to a model: a switch of its template's, or a level, of which one server's `none` is off.
  const thinking = record(model.thinking)
  const byEffort = thinking?.byEffort === true
  const isOffered = thinking?.switch === true
  const isSwitch = isOffered && !byEffort
  const hasLevels = thinking?.levels === true && !isSwitch
  const takes = [...(isOffered ? ['off'] : []), ...(hasLevels ? ['low', 'medium', 'high'] : isOffered ? ['medium'] : [])]
  return [
    {
      id: model.id,
      name: String(model.name ?? model.id),
      reasoning: takes.length > 0,
      // A level that is not named here is shown; `null` hides it.
      thinkingLevelMap: Object.fromEntries(LEVELS.map((level) => [level, takes.includes(level) ? (level === 'off' && byEffort ? 'none' : level) : null])),
      input: model.pictures === true ? ['text', 'image'] : ['text'],
      cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0 },
      contextWindow: model.context,
      maxTokens: Math.min(MOST_ANSWERED, Math.floor(model.context / 2)),
      compat: {
        supportsStore: false,
        supportsUsageInStreaming: true,
        supportsStrictMode: false,
        maxTokensField: 'max_tokens',
        supportsReasoningEffort: hasLevels || (isOffered && byEffort),
        ...(isSwitch ? { thinkingFormat: 'qwen-chat-template' } : {})
      }
    }
  ]
}

/**
 * How the model can be given the families. Pi takes a deferred server with its
 * search off, and the model could then reach none of its tools. What the search
 * finds changes the tools of a conversation under way, which has a local model
 * read all of it again: one is given them from the start, by `codemode`, whose
 * description is short where theirs are long.
 */
function exposureFor(pi: PiApi, isLocal: boolean): McpServer['exposure'] {
  if (isLocal) return reaches(pi, 'codemode') ? 'codemode' : 'direct'
  return reaches(pi, 'tool_search') ? 'deferred' : 'direct'
}

/**
 * Registers each family in `families`, and answers the names Pi did not take.
 * The model reaches a family's tools as `exposure` says, but for the ones the
 * family names as `direct`. With an `exposure` of `direct`, or a Pi that refuses
 * another, it is given them all at once. Registering a family again replaces
 * it.
 */
function registerFamilies(pi: PiApi, families: string | undefined, exposure: McpServer['exposure']): string[] {
  const missing: string[] = []
  for (const [name, given] of Object.entries(record(parsed(families ?? '')) ?? {})) {
    const family = record(given)
    if (typeof family?.url !== 'string') continue
    const server = {
      url: family.url,
      // Pi reads the variable; the token is in no config of its own.
      headers: { Authorization: 'Bearer ${FLOTI_AGENT_TOKEN}' },
      timeout: TOOL_TIMEOUT_SECS
    }
    const direct = Array.isArray(family.direct) ? family.direct.map(String) : []
    const indirect: McpServer = {
      ...server,
      exposure,
      toolExposure: Object.fromEntries(direct.map((tool) => [tool, 'direct' as const])),
      description: String(family.description ?? '')
    }
    if (exposure !== 'direct' && takes(pi, name, indirect)) continue
    if (!takes(pi, name, { ...server, exposure: 'direct' })) missing.push(name)
  }
  return missing
}

/** Whether Pi has its own `tool` that reaches others: the user can turn it off, or leave it out. */
function reaches(pi: PiApi, tool: string): boolean {
  return pi.getAllTools().some(({ name, reachesTools }) => name === tool && reachesTools !== undefined)
}

/** Whether Pi took `server` as `name`. */
function takes(pi: PiApi, name: string, server: McpServer): boolean {
  try {
    pi.registerMcpServer(name, server)
    return true
  } catch {
    return false
  }
}

/**
 * What keeps `pi.json` in the launch folder `folder`, whole or not at all, and
 * only where it says something new. Nothing that goes wrong here reaches Pi.
 */
function noteKeeper(pi: PiApi, folder: string | undefined): (ctx: PiContext) => void {
  let kept = ''
  return (ctx) => {
    if (!folder) return
    const file = join(folder, 'pi.json')
    const temporary = `${file}.${process.pid}.tmp`
    try {
      const usage = ctx.getContextUsage?.()
      const text = JSON.stringify({
        version: 1,
        sessionId: ctx.sessionManager?.getSessionId(),
        // Unknown until Pi's next answer after a compaction.
        contextTokens: usage?.tokens ?? null,
        contextWindow: usage?.contextWindow ?? null,
        commands: pi.getCommands().map(({ name, description, source }) => ({ name, description, source }))
      })
      if (text === kept) return
      writeFileSync(temporary, text)
      renameSync(temporary, file)
      kept = text
    } catch {
      // The next event writes it again.
      try {
        rmSync(temporary, { force: true })
      } catch {
        // It goes with the launch folder.
      }
    }
  }
}

/** The conversation Pi is in, as far as it says. */
function conversation(ctx: PiContext): { sessionId?: string | undefined; sessionFile?: string | undefined } {
  try {
    return { sessionId: ctx.sessionManager?.getSessionId(), sessionFile: ctx.sessionManager?.getSessionFile() }
  } catch {
    // A context Pi has replaced throws.
    return {}
  }
}

/** Runs `floti hook pi` with `event` on its input. It never rejects. */
function runHook(program: string, event: Record<string, unknown>): Promise<Ran> {
  return new Promise((resolve) => {
    if (program === '') {
      resolve({ problem: 'its hook is not set' })
      return
    }
    let input: string
    let child: ChildProcessByStdio<Writable, Readable, null>
    try {
      input = JSON.stringify(event)
      child = spawn(program, ['hook', 'pi'], { stdio: ['pipe', 'pipe', 'ignore'], windowsHide: true })
    } catch {
      resolve({ problem: 'its hook could not run' })
      return
    }
    let out = ''
    const end = (ran: Ran): void => {
      clearTimeout(deadline)
      resolve(ran)
    }
    const stop = (problem: string): void => {
      child.kill()
      end({ problem })
    }
    const deadline = setTimeout(() => stop('its hook did not answer in time'), HOOK_DEADLINE_MS)
    child.on('error', () => end({ problem: 'its hook could not run' }))
    child.on('close', (code) => end({ code, out }))
    // One that ended before it read its input: its code says how.
    child.stdin.on('error', () => undefined)
    child.stdout.setEncoding('utf8')
    child.stdout.on('data', (text: string) => {
      out += text
      if (out.length > ANSWER_LIMIT) stop('its hook gave no answer')
    })
    child.stdin.end(input)
  })
}

/** What becomes of a tool call the hook ended on as `ran` says. */
function verdictOf(ran: Ran, dontAsk: boolean): Verdict {
  const undecided = (problem: string): Verdict =>
    dontAsk
      ? { answer: 'refuse', reason: `Floti refused it: Floti could not check it, as ${problem}.` }
      : { answer: 'ask', problem: `Floti could not check this, as ${problem}.` }
  if ('problem' in ran) return undecided(ran.problem)
  // The hook decided, and could not say what.
  if (ran.code === 2) return { answer: 'refuse', reason: 'Floti refused it: its hook could not give its answer.' }
  if (ran.code !== 0) return undecided('its hook failed')
  const said = record(parsed(ran.out))
  switch (said?.answer) {
    case 'allow':
    case 'none':
      return { answer: 'run' }
    case 'deny':
      return { answer: 'refuse', reason: typeof said.reason === 'string' ? said.reason : 'Floti refused it.' }
    case 'ask':
      return dontAsk ? { answer: 'refuse', reason: "Floti refused it: Don't ask mode asks nobody." } : { answer: 'ask' }
    default:
      return undecided('its hook gave no answer')
  }
}

/** Whether nothing in the project's `.pi` starts a program once the project is trusted. */
function runsNothing(cwd: string | undefined): boolean {
  if (cwd === undefined) return false
  const own = join(cwd, '.pi')
  // Its MCP servers are commands as well.
  if (existsSync(join(own, 'extensions')) || existsSync(join(own, 'mcp.json'))) return false
  const file = join(own, 'settings.json')
  if (!existsSync(file)) return true
  try {
    const settings = record(parsed(readFileSync(file, 'utf8').replace(/^\uFEFF/, '')))
    return settings !== undefined && PROGRAM_SETTINGS.every((key) => isNothing(settings[key]))
  } catch {
    return false
  }
}

function isNothing(value: unknown): boolean {
  return value === undefined || value === null || (Array.isArray(value) && value.length === 0)
}

function isShell(event: PiEvent): boolean {
  return event.toolName === 'bash' || event.toolName === 'powershell'
}

/** Pi's own tools whose path says what they act on. Any other tool's input may hold more than a path. */
const FILE_TOOLS = ['read', 'write', 'edit', 'grep', 'find', 'ls']

function titleOf(event: PiEvent): string {
  return isShell(event) ? 'Run this command?' : `Allow ${shown(event.toolName ?? 'this tool')}?`
}

/** What a call acts on: its command, the path of one of Pi's file tools, or else all it was given. */
function messageOf(event: PiEvent, problem: string | undefined): string {
  const input = record(event.input)
  const isFile = FILE_TOOLS.includes(event.toolName ?? '')
  const subject = isShell(event) ? input?.command : isFile ? input?.path : undefined
  const text = shown(typeof subject === 'string' ? subject : (JSON.stringify(event.input) ?? ''))
  const more = text.length - SHOWN_LIMIT
  const cut = more > 0 ? `${text.slice(0, SHOWN_LIMIT)}\n(${more} more characters)` : text
  return problem === undefined ? cut : `${cut}\n\n${problem}`
}

/** `text` with each character that is not seen, or that changes how the rest is, as its code. */
function shown(text: string): string {
  return text.replace(/[\p{Cc}\p{Cf}\u2028\u2029]/gu, (c) =>
    c === '\n' || c === '\t' ? c : `<U+${(c.codePointAt(0) ?? 0).toString(16).toUpperCase().padStart(4, '0')}>`
  )
}

function parsed(text: string): unknown {
  try {
    return JSON.parse(text)
  } catch {
    return undefined
  }
}

function record(value: unknown): Record<string, unknown> | undefined {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined
}
