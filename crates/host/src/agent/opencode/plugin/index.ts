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
 * It is told everything by its options, and uses nothing but Node's own
 * modules. OpenCode runs it as it is, so it holds only TypeScript that erases
 * to JavaScript.
 */
import { existsSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

/** What the host reads of this plugin, in the launch folder. */
const NOTE_FILE = 'opencode.json'

/** The launch's first message, in the launch folder until it is sent. */
const FIRST_MESSAGE_FILE = 'first-message.txt'

/** How often a marked session is looked at, in case the service closed it. */
const LOOK_EVERY_MS = 1_000

/** Where what must outlive a reload of the plugin is kept, as OpenCode loads it again when a config file changes. */
const KEPT = Symbol.for('floti.opencode')

/** Tells a message of Floti's own from one of the screen's. */
const FROM_FLOTI = { floti: true }

/** A model of no provider: a request that is given it is not made. */
const NO_MODEL: Model = { providerID: 'floti', id: 'stopped' }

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
  effect: 'allow' | 'ask' | 'deny'
  message?: string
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
  permission: { hook(name: 'evaluate', run: (event: Evaluation) => Promise<void> | void): Promise<unknown> }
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

    await ctx.permission.hook('evaluate', (event) => {
      const why = problem ?? held.get(event.sessionID)
      if (why !== undefined) {
        event.effect = 'deny'
        event.message = refusal(why)
      } else if (event.effect === 'allow') {
        event.effect = 'ask'
      }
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
    note(launch, problem)
    if (problem !== undefined) return () => undefined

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
        send().catch((error: unknown) => note(launch, `the first message was not sent (${messageOf(error)})`))
      }, 0)
    }

    return () => clearInterval(watch)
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

/** Keeps in the launch folder what the host is told, whole or not at all. */
function note(launch: Launch, problem: string | undefined): void {
  const file = join(launch.folder, NOTE_FILE)
  const temporary = `${file}.${process.pid}.tmp`
  try {
    writeFileSync(temporary, JSON.stringify({ version: 1, sessionId: launch.sessionID, problem: problem ?? null }))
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

function record(value: unknown): Record<string, unknown> | undefined {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined
}
