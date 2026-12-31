/**
 * Floti's plugin for OpenCode, given to one launch in its inline config.
 *
 * It makes the launch's session itself, under the id Floti gave it, and marks
 * it. OpenCode's background service takes up any turn it finds cut off or
 * running, without this plugin and so without Floti's rules, but for a marked
 * session's. It closes such a session instead, and writing the mark again
 * opens it.
 *
 * OpenCode's screen puts a model of its own on the session with each message
 * it sends, so the model and the effort chosen in Floti are set as the message
 * comes in. One the user picks in OpenCode later stands.
 *
 * It fails closed: while the session is not made, marked and on its model, no
 * message goes out and no tool runs. A message is refused as it comes in, and
 * should its turn begin all the same, each request of it is given a model there
 * is none of, which OpenCode ends the turn on before it sends anything.
 *
 * Every action OpenCode would ask its permissions for is put to `floti hook
 * opencode`, which answers by the launch's rules and mode, for the session and
 * its subagents alike. A hook that is missing, fails, is late or says something
 * else is a refusal. Two things OpenCode runs without asking are put to it
 * before they run: a command line it finds no command in, such as one that only
 * writes to a file, and a tool of another plugin.
 *
 * What only OpenCode knows, how full the context is and its commands, it keeps
 * in the launch folder for the host.
 *
 * It is told of the launch by its options and of the hook by its environment,
 * and uses nothing but Node's own modules. OpenCode runs it as it is, so it holds only TypeScript that erases
 * to JavaScript.
 */
import { spawn, type ChildProcessByStdio } from 'node:child_process'
import { existsSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import type { Readable, Writable } from 'node:stream'

/** What the host reads of this plugin, in the launch folder. */
const NOTE_FILE = 'opencode.json'

/** The launch's first message, in the launch folder until it is sent. */
const FIRST_MESSAGE_FILE = 'first-message.txt'

/** The session on screen, which the plugin's other part (`tui.ts`) keeps in the launch folder. */
const SCREEN_FILE = 'screen.json'

/** How often that is looked at. */
const SCREEN_EVERY_MS = 250

/** How long the hook may take over one event before it counts as failed. */
const HOOK_DEADLINE_MS = 30_000

/** More than any answer of the hook's. */
const ANSWER_LIMIT = 64 * 1024

/** How many tool calls are remembered, of which only the running ones are asked about. */
const CALLS_KEPT = 500

/** How often a marked session is looked at, in case the service closed it. */
const LOOK_EVERY_MS = 1_000

/** Where what must outlive a reload of the plugin is kept, as OpenCode loads it again when a config file changes. */
const KEPT = Symbol.for('floti.opencode')

/** Tells a message of Floti's own from one of the screen's. */
const FROM_FLOTI = { floti: true }

/** A model of no provider: a request that is given it is not made. */
const NO_MODEL: Model = { providerID: 'floti', id: 'stopped' }

/** OpenCode's tools that ask for a folder outside the project, and then for what they do there. */
const ASK_AGAIN = new Set(['shell', 'read', 'write', 'edit', 'patch', 'glob', 'grep'])

/** OpenCode's other tools, which ask for themselves or act on nothing outside the session. */
const BUILT_IN = new Set([...ASK_AGAIN, 'webfetch', 'websearch', 'question', 'todowrite', 'skill', 'subagent', 'execute'])

/** What begins a part of a command line that may run no command: a change of folder, a keyword, a declaration. */
const NO_COMMAND =
  /^(?:cd|chdir|popd|pushd|push-location|pop-location|set-location|if|then|else|elif|fi|for|foreach|while|until|do|done|case|esac|function|time|export|declare|local|readonly|typeset|unset|alias|set)$/i

// What is used of OpenCode's plugin API (its `@opencode/plugin/promise`).

export interface Model {
  providerID: string
  id: string
  variant?: string | undefined
}

export interface Session {
  id: string
  parentID?: string
  model?: Model
  metadata?: Record<string, unknown>
  location?: { directory: string }
}

export interface Evaluation {
  sessionID: string
  action: string
  resources: readonly string[]
  metadata?: Record<string, unknown>
  source?: { id?: string; messageID?: string }
  effect: 'allow' | 'ask' | 'deny'
  message?: string
}

/** A tool call about to run. */
export interface Calling {
  tool: string
  info?: { name?: string; description?: string; options?: { namespace?: string } }
  sessionID: string
  agent?: string
  messageID?: string
  id: string
  input: unknown
}

export interface Happened {
  type: string
  data?: Record<string, unknown>
}

export interface Prompted {
  sessionID: string
  metadata?: Record<string, unknown>
}

/** A request about to be made, with the model it goes to. */
export interface Resolving {
  sessionID: string
  kind: 'primary' | 'compaction' | 'title' | 'generate'
  model: Model
}

export interface OpenCode {
  options: unknown
  location: { directory: string }
  permission: {
    hook(name: 'evaluate', run: (event: Evaluation) => Promise<void> | void): Promise<unknown>
    /** Asks as a tool of OpenCode's own does. It rejects where the answer is no. */
    assert(input: {
      sessionID: string
      agent?: string | undefined
      action: string
      resources: string[]
      metadata?: Record<string, unknown>
      source: { type: 'tool'; messageID?: string | undefined; id: string }
    }): Promise<unknown>
  }
  tool: { hook(name: 'execute.before', run: (event: Calling) => Promise<void>): Promise<unknown> }
  mcp: { list(): Promise<{ data: readonly { name: string }[] }> }
  command: { list(): Promise<{ data: readonly { name: string; description?: string }[] }> }
  model: { list(): Promise<{ data: readonly { providerID: string; id: string; limit?: { context?: number } }[] }> }
  event: { subscribe(options: { signal: AbortSignal }): AsyncIterable<Happened> }
  session: {
    hook(name: 'prompt', run: (event: Prompted) => Promise<void> | void): Promise<unknown>
    hook(name: 'experimental.model.resolve', run: (event: Resolving) => void): Promise<unknown>
    create(input: {
      id: string
      model?: Model
      metadata: Record<string, unknown>
      location: { directory: string }
    }): Promise<Session>
    get(input: { sessionID: string }): Promise<Session>
    update(input: { sessionID: string; metadata: Record<string, unknown> }): Promise<unknown>
    switchModel(input: { sessionID: string; model: Model }): Promise<unknown>
    prompt(input: { sessionID: string; text: string; metadata: Record<string, unknown> }): Promise<unknown>
    interrupt(input: { sessionID: string }): Promise<unknown>
  }
}

/** What Floti says of the launch. */
interface Launch {
  /** The launch folder. */
  folder: string
  sessionID: string
  model?: { providerID: string; id: string } | undefined
  effort?: string | undefined
}

/** What becomes of an action. */
export type Verdict = { answer: 'run' } | { answer: 'ask' } | { answer: 'refuse'; reason: string }

/** A tool call, from before it runs. */
interface Call {
  tool: string
  input: unknown
  /** The server or plugin it is a tool of, and its name there. */
  server?: string | undefined
  name?: string | undefined
  /** What runs its command. */
  shell?: string | undefined
  /** What becomes of it, where that is settled before it runs. */
  verdict?: Promise<Verdict>
  /** Whether a person has allowed it already. */
  allowed: boolean
}

/** What outlives a reload. */
interface Kept {
  /** Whether a message of this launch has had its model set. */
  begun: boolean
  /** Whether the screen has sent a message since Floti last did, and so goes by the session's model. */
  follows: boolean
  /** Whether the user has picked another model or effort. */
  left: boolean
  /** Whether the first message has been taken from its file. */
  sent: boolean
}

export default {
  id: 'floti',

  async setup(ctx: OpenCode): Promise<() => void> {
    const launch = launchIn(ctx.options)
    const kept = keptHere()
    /** Why nothing may run, until everything is in place. */
    let problem: string | undefined = 'it is still starting'
    /** Every session of the user's own that has had a message, and the launch's. */
    const marked = new Set<string>()
    /** Why a session may not go on, by its id: its last message could not be made ready. */
    const held = new Map<string, string>()
    /** The session on screen, whose state and conversation are the host's. */
    let shown = launch?.sessionID
    /** The sessions with a turn that runs. */
    const running = new Set<string>()

    const program = process.env.FLOTI_OPENCODE_HOOK ?? ''
    let hooks: Promise<unknown> = Promise.resolve()
    /** Runs the hook on `event`, after every run before it, so the last status written is the latest. */
    const hook = (event: string, more: Record<string, unknown> = {}): Promise<Ran> => {
      const ran = hooks.then(() =>
        runHook(program, { event, pid: process.pid, cwd: ctx.location.directory, sessionId: shown, ...more })
      )
      hooks = ran
      return ran
    }
    const tellSession = (): void => void hook('session', { running: shown !== undefined && running.has(shown) })

    const calls = new Map<string, Call>()
    const decide = async (action: string, resources: readonly string[], call?: Call, more: object = {}): Promise<Verdict> =>
      verdictOf(
        await hook('evaluate', {
          action,
          resources,
          ...(call && {
            call: { tool: call.tool, input: call.input, server: call.server, name: call.name },
            shell: call.shell
          }),
          ...more
        })
      )

    /** What becomes of an action OpenCode asks its permissions for. */
    const judge = async (event: Evaluation): Promise<Verdict> => {
      const callId = event.source?.id
      const call = callId === undefined ? undefined : calls.get(callId)
      if (call?.allowed) return { answer: 'run' }
      const decided = await call?.verdict
      if (event.action === call?.tool && decided !== undefined) return decided
      if (event.action === 'external_directory' && call !== undefined && ASK_AGAIN.has(call.tool)) {
        // What it does in that folder is asked for next, and decided then.
        return decided?.answer === 'refuse' ? decided : { answer: 'run' }
      }
      return decide(event.action, event.resources, call, { metadata: event.metadata, callId })
    }

    await ctx.permission.hook('evaluate', async (event) => {
      const why = problem ?? held.get(event.sessionID)
      if (why !== undefined) {
        event.effect = 'deny'
        event.message = refusal(why)
        return
      }
      if (event.effect === 'deny') return
      const verdict = await judge(event)
      if (verdict.answer === 'refuse') {
        event.effect = 'deny'
        event.message = verdict.reason
      } else {
        event.effect = verdict.answer === 'run' ? 'allow' : 'ask'
      }
    })

    await ctx.tool.hook('execute.before', async (event) => {
      const why = problem ?? held.get(event.sessionID)
      if (why !== undefined) throw new Error(refusal(why))
      const call: Call = { tool: event.tool, input: event.input, allowed: false }
      const space = event.info?.options?.namespace
      if (!BUILT_IN.has(event.tool) && space !== undefined) {
        call.server = space
        call.name = event.info?.name ?? event.tool
      }
      calls.set(event.id, call)
      for (const [oldest] of calls) {
        if (calls.size <= CALLS_KEPT) break
        calls.delete(oldest)
      }

      const isCommand = event.tool === 'shell'
      if (!isCommand && (BUILT_IN.has(event.tool) || (await isServer(ctx, space)))) return
      const line = isCommand ? String(record(event.input)?.command ?? '') : ''
      const resources = isCommand ? [line] : ['*']
      if (isCommand) call.shell = shellOf(event)
      call.verdict = decide(event.tool, resources, call, { callId: event.id })
      const verdict = await call.verdict
      if (verdict.answer === 'refuse') throw new Error(verdict.reason)
      if (verdict.answer === 'run' || (isCommand && namesCommand(line))) return
      await ctx.permission.assert({
        sessionID: event.sessionID,
        agent: event.agent,
        action: event.tool,
        resources,
        metadata: { input: event.input },
        source: { type: 'tool', messageID: event.messageID, id: event.id }
      })
      call.allowed = true
    })

    await ctx.session.hook('prompt', async (event) => {
      if (problem !== undefined) throw new Error(refusal(problem))
      try {
        const session = await ctx.session.get({ sessionID: event.sessionID })
        if (session.parentID === undefined) {
          await mark(ctx, session)
          marked.add(session.id)
        }
        if (session.id === launch?.sessionID) {
          const { model, then } = modelFor(launch, kept, session.model, event.metadata?.floti === true)
          if (model !== undefined) await ctx.session.switchModel({ sessionID: session.id, model })
          Object.assign(kept, then)
        }
        held.delete(event.sessionID)
      } catch (error) {
        const why = `a message could not be made ready (${messageOf(error)})`
        held.set(event.sessionID, why)
        throw new Error(refusal(why), { cause: error })
      }
    })

    await ctx.session.hook('experimental.model.resolve', (event) => {
      if (problem !== undefined || held.has(event.sessionID)) {
        event.model = NO_MODEL
        // It may have ended by itself.
        ctx.session.interrupt({ sessionID: event.sessionID }).catch(() => undefined)
      } else if (event.sessionID === launch?.sessionID && event.kind === 'primary' && !kept.begun) {
        // A turn that no message began. OpenCode refuses a model of another provider here, and so sends nothing.
        event.model = withEffort(launch.model ?? event.model, launch.effort ?? event.model.variant)
      }
    })

    if (launch === undefined) {
      problem = 'its settings did not reach OpenCode'
      return () => undefined
    }
    const own = launch.sessionID
    const stop = new AbortController()
    const told: Told = { commands: [] }
    /** Why the first message did not go, which stops nothing else. */
    let unsent: string | undefined
    const keepNote = (): void => note(launch, problem ?? unsent, told)

    try {
      const session = await ctx.session.create({
        id: own,
        ...(launch.model && { model: withEffort(launch.model, launch.effort) }),
        metadata: marking(own),
        location: { directory: ctx.location.directory }
      })
      await mark(ctx, session)
      marked.add(own)
      problem = undefined
      // OpenCode sets a plugin up once for each folder it works in. One that is not
      // the session's keeps the rules there, and leaves the session to the other.
      if (session.location !== undefined && session.location.directory !== ctx.location.directory) return () => undefined
    } catch (error) {
      problem = `the session could not be made (${messageOf(error)})`
    }
    keepNote()
    if (problem !== undefined) return () => undefined
    tellSession()

    /** One thing that happened in this process, in any session of it, the subagents' too. */
    const seen = async ({ type, data }: Happened): Promise<void> => {
      const sessionID = typeof data?.sessionID === 'string' ? data.sessionID : undefined
      if (sessionID === undefined) return
      if (type === 'session.execution.started') running.add(sessionID)
      const ended = /^session\.execution\.(?:succeeded|failed|interrupted)$/.test(type)
      if (ended) running.delete(sessionID)
      if (sessionID !== shown) return
      if (type === 'session.execution.failed') void hook('failed', { message: messageIn(data?.error) })
      else if (ended || type === 'session.execution.started') tellSession()
      if (type === 'session.step.ended') {
        told.contextTokens = tokensIn(data?.tokens)
        const { model } = await ctx.session.get({ sessionID })
        const { data: models } = await ctx.model.list()
        told.contextWindow = models.find((one) => one.providerID === model?.providerID && one.id === model.id)?.limit?.context
        keepNote()
      } else if (type === 'session.compaction.ended') {
        // Not known until the next answer.
        told.contextTokens = undefined
        keepNote()
      }
    }
    const listen = async (): Promise<void> => {
      for await (const event of ctx.event.subscribe({ signal: stop.signal })) {
        await seen(event).catch(() => undefined)
      }
    }
    void listen().catch(() => undefined)

    const learnCommands = async (): Promise<void> => {
      const { data } = await ctx.command.list()
      told.commands = data.map(({ name, description }) => ({ name, description }))
      keepNote()
    }

    const look = setInterval(() => {
      const now = screenIn(launch.folder)
      if (now === undefined || now === shown) return
      shown = now
      told.contextTokens = undefined
      tellSession()
    }, SCREEN_EVERY_MS)

    let looking = false
    const watch = setInterval(() => {
      if (looking) return
      looking = true
      const looks = [...marked].map(async (sessionID) => mark(ctx, await ctx.session.get({ sessionID })))
      // A session that is gone, or one that cannot be read now: the next look comes soon.
      void Promise.allSettled(looks).then(() => (looking = false))
    }, LOOK_EVERY_MS)

    const file = join(launch.folder, FIRST_MESSAGE_FILE)
    if (!kept.sent && existsSync(file)) {
      kept.sent = true
      // Not awaited: OpenCode holds a message until its plugins are set up.
      setTimeout(() => {
        const send = async (): Promise<void> => {
          await ctx.session.prompt({ sessionID: own, text: readFileSync(file, 'utf8'), metadata: FROM_FLOTI })
          rmSync(file, { force: true })
        }
        send().catch((error: unknown) => {
          unsent = `the first message was not sent (${messageOf(error)})`
          keepNote()
        })
      }, 0)
    }
    // After setup too: the commands come from plugins as well.
    setTimeout(() => void learnCommands().catch(() => undefined), 0)

    return () => {
      stop.abort()
      clearInterval(look)
      clearInterval(watch)
    }
  }
}

/** What marks the session `id`. */
function marking(id: string): Record<string, unknown> {
  return { codemodeAgent: { childID: id, structured: false } }
}

/** Marks `session`, where it is not marked or the service has closed it. */
async function mark(ctx: OpenCode, session: Session): Promise<void> {
  const has = record(session.metadata?.codemodeAgent)
  if (has !== undefined && has.closed !== true) return
  await ctx.session.update({ sessionID: session.id, metadata: { ...session.metadata, ...marking(session.id) } })
}

/**
 * The model to put the launch's session on as a message comes in, or none where
 * it is on the right one, and what to keep of it once it is. `now` is what it is
 * on, which a message of the screen's has just set, and `ours` says the message
 * is Floti's.
 *
 * The first message of a launch, whoever sends it, goes to the launch's
 * choice. The screen's first after one of Floti's comes with what the screen
 * remembers for that model, so it does too. What it says after that is the
 * user's.
 */
function modelFor(
  launch: Launch,
  kept: Kept,
  now: Model | undefined,
  ours: boolean
): { model?: Model; then: Partial<Kept> } {
  const base = launch.model ?? now
  if (kept.left || base === undefined || (launch.model === undefined && launch.effort === undefined)) return { then: {} }
  const then = { begun: true, follows: !ours }
  const wanted = withEffort(base, launch.effort)
  const isModel = now?.providerID === wanted.providerID && now.id === wanted.id
  if (isModel && (wanted.variant === undefined || now.variant === wanted.variant)) return { then }
  if (!kept.begun || ours || (isModel && !kept.follows)) return { model: wanted, then }
  return { then: { ...then, left: true } }
}

function withEffort(model: Model, effort: string | undefined): Model {
  return { providerID: model.providerID, id: model.id, ...(effort !== undefined && { variant: effort }) }
}

/** Whether `space` is a tool server's, whose tools OpenCode asks for itself. */
async function isServer(ctx: OpenCode, space: string | undefined): Promise<boolean> {
  if (space === undefined) return false
  try {
    const { data } = await ctx.mcp.list()
    return data.some(({ name }) => name.replace(/[^A-Za-z0-9_-]/g, '_') === space)
  } catch {
    // Asked for here, then: that it is asked for again is settled by its call.
    return false
  }
}

/** The shell a command goes to, which OpenCode names in what it tells the model of the tool. */
function shellOf(event: Calling): string {
  const named = /Commands run on \S+ using (\S+)\./.exec(event.info?.description ?? '')?.[1]
  return named ?? (process.platform === 'win32' ? 'powershell' : 'sh')
}

/** Whether OpenCode is sure to find a command in `line`, and so to ask for it. */
export function namesCommand(line: string): boolean {
  return line.split(/&&|\|\||[;|\n]/).some((part) => {
    const first = /^\s*([A-Za-z][\w.-]*)(?=\s|$)/.exec(part)?.[1]
    return first !== undefined && !NO_COMMAND.test(first)
  })
}

/** How one run of the hook ended: what it printed and its code, or why there is neither. */
type Ran = { code: number | null; out: string } | { problem: string }

/** Runs `floti hook opencode` with `event` on its input. It never rejects. */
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
      child = spawn(program, ['hook', 'opencode'], { stdio: ['pipe', 'pipe', 'ignore'], windowsHide: true })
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

/** What becomes of an action the hook ended on as `ran` says: only an answer it knows lets it go on. */
function verdictOf(ran: Ran): Verdict {
  const refuse = (problem: string): Verdict => ({
    answer: 'refuse',
    reason: `Floti refused it: Floti could not check it, as ${problem}.`
  })
  if ('problem' in ran) return refuse(ran.problem)
  if (ran.code !== 0) return refuse('its hook failed')
  const said = record(parsed(ran.out))
  switch (said?.answer) {
    case 'allow':
    case 'none':
      return { answer: 'run' }
    case 'ask':
      return { answer: 'ask' }
    case 'deny':
      return { answer: 'refuse', reason: typeof said.reason === 'string' ? said.reason : 'Floti refused it.' }
    default:
      return refuse('its hook gave no answer')
  }
}

/** What only OpenCode knows of the session on screen. */
interface Told {
  contextTokens?: number | undefined
  contextWindow?: number | undefined
  commands: { name: string; description?: string | undefined }[]
}

/** The tokens in the context after a request that used `tokens`. */
function tokensIn(tokens: unknown): number | undefined {
  const used = record(tokens)
  if (used === undefined) return undefined
  const cache = record(used.cache)
  const counts = [used.input, used.output, used.reasoning, cache?.read, cache?.write]
  return counts.reduce<number>((sum, count) => sum + (typeof count === 'number' ? count : 0), 0)
}

/** The session the plugin's other part last saw on screen. */
function screenIn(folder: string): string | undefined {
  try {
    const sessionID = record(parsed(readFileSync(join(folder, SCREEN_FILE), 'utf8')))?.sessionID
    return typeof sessionID === 'string' ? sessionID : undefined
  } catch {
    // It has not said yet.
    return undefined
  }
}

/** Keeps in the launch folder what the host is told, whole or not at all. */
function note(launch: Launch, problem: string | undefined, told: Told): void {
  const file = join(launch.folder, NOTE_FILE)
  const temporary = `${file}.${process.pid}.tmp`
  try {
    writeFileSync(
      temporary,
      JSON.stringify({
        version: 1,
        sessionId: launch.sessionID,
        problem: problem ?? null,
        contextTokens: told.contextTokens ?? null,
        contextWindow: told.contextWindow ?? null,
        commands: told.commands
      })
    )
    renameSync(temporary, file)
  } catch {
    // The host says it does not know.
    rmSync(temporary, { force: true })
  }
}

function refusal(problem: string): string {
  return `Floti stopped this, as ${problem}. Start the session again.`
}

function launchIn(options: unknown): Launch | undefined {
  const given = record(options)
  const { folder, sessionID, model, effort } = given ?? {}
  if (typeof folder !== 'string' || typeof sessionID !== 'string') return undefined
  const { providerID, id } = record(model) ?? {}
  return {
    folder,
    sessionID,
    model: typeof providerID === 'string' && typeof id === 'string' ? { providerID, id } : undefined,
    effort: typeof effort === 'string' ? effort : undefined
  }
}

function keptHere(): Kept {
  const here = globalThis as { [KEPT]?: Kept }
  return (here[KEPT] ??= { begun: false, follows: false, left: false, sent: false })
}

function messageOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}

/** What an error of OpenCode's, as an event carries it, says. */
function messageIn(error: unknown): string | undefined {
  const { message, data } = record(error) ?? {}
  const said = message ?? record(data)?.message
  return typeof said === 'string' ? said : undefined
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
