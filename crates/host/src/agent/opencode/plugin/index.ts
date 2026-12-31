/**
 * Floti's plugin for OpenCode, given to one launch in its inline config.
 *
 * It makes the launch's session itself, under the id Floti gave it, and marks
 * it. A session that is reopened is never made: one that is not there is a
 * problem. OpenCode's background service takes up any turn it finds cut off or
 * running, without this plugin and so without Floti's rules, but for a marked
 * session's. It closes such a session instead, and writing the mark again
 * opens it.
 *
 * OpenCode's screen puts a model of its own on the session with each message
 * it sends, so the model and the effort chosen in Floti, or those a reopened
 * session had, are set as the launch's first message comes in. One the user
 * picks in OpenCode after it stands. A subagent works on the model of the
 * session it works for, unless its definition names one, whatever its call
 * asks for, and a title or a summary is made by the session's own model.
 *
 * It fails closed: while the session is not made, marked and on its model, no
 * message goes out and no tool runs. A message is refused as it comes in, and
 * should its turn begin all the same, each request of it is given a model there
 * is none of, which OpenCode ends the turn on before it sends anything. That
 * holds a summary the user asks for as well, which is no message.
 *
 * A request goes out without the tools of a server that is still starting, so
 * the first message waits for Floti's, and the session is told of any it goes
 * on without.
 *
 * Every action OpenCode would ask its permissions for is put to `floti hook
 * opencode`, which answers by the launch's rules and mode, for the session and
 * its subagents alike. A hook that is missing, fails, is late or says something
 * else is a refusal. Some of it is asked for before it runs, as OpenCode would
 * not ask, or not for all of it: a command line that is more than plain
 * commands, whole, and a tool of another plugin. A person's yes there answers
 * OpenCode's own question for the same thing once. The tools of servers run
 * inside a script (Code Mode), where all that OpenCode asks for names the
 * script's call: each question is then one of its own, and its server and tool
 * are read from the action.
 *
 * What the user has allowed for good in OpenCode's own dialog is not asked
 * again, where Floti would only ask.
 *
 * Whether the session is ready, and what only OpenCode knows, how full the
 * context is and its commands, it keeps in the launch folder for the host,
 * which sends no message before the session is ready.
 *
 * What a person is asked, by OpenCode's own dialog, it tells the hook as well, so
 * that a client is shown it. The host has it do what no key does, by orders in
 * the launch folder: stop every turn, the subagents' too, with a no to what is
 * asked, and answer a subagent's request.
 *
 * What is said and done in the session it writes as it happens to a file of
 * its own in the launch folder, a line for each thing, which the host makes the
 * chat of. It begins with what was there before, leaves out pictures and what
 * only a provider has use for, and loses its older half where it grows too large.
 * What a call leaves running in the background is in it before the turn goes on:
 * OpenCode tells of events and of its state apart, so the host may know that a
 * turn is over before the events of it are written.
 *
 * It is told of the launch by its options and of the hook by its environment,
 * and uses nothing but Node's own modules. OpenCode runs it as it is, so it
 * holds only TypeScript that erases to JavaScript.
 */
import { spawn, type ChildProcessByStdio } from 'node:child_process'
import { appendFileSync, existsSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import type { Readable, Writable } from 'node:stream'

/** What the host reads of this plugin, in the launch folder. */
const NOTE_FILE = 'opencode.json'

/** The session on screen, which the plugin's other part (`tui.ts`) keeps in the launch folder. */
const SCREEN_FILE = 'screen.json'

/** How large the file of a conversation may grow. */
const CHAT_LIMIT = 32 * 1024 * 1024

/** How often such a file is tried to be replaced while the host reads it. */
const REPLACE_TRIES = 40
const REPLACE_EVERY_MS = 50

/** The events a chat is made of. */
const CHATTED = new Set([
  'session.inbox.delivered',
  'session.synthetic',
  'session.skill.activated',
  'session.shell.started',
  'session.shell.ended',
  'session.step.started',
  'session.step.ended',
  'session.step.failed',
  'session.text.ended',
  'session.reasoning.ended',
  'session.tool.called',
  'session.tool.success',
  'session.tool.failed',
  'session.compaction.ended',
  'session.model.selected',
  'session.execution.succeeded',
  'session.execution.failed',
  'session.execution.interrupted'
])

/** What a line of a chat leaves out, and the most of a text it has: more of what was said than of the rest. */
const LEFT_OUT = new Set(['native', 'snapshot', 'credentialID', 'instructionDelta'])
const SAID_LIMIT = 1024 * 1024
const TEXT_LIMIT = 64 * 1024

/** What a line that was undone is put in. */
const UNDONE = '{"undone":'

/** How often that is looked at. */
const SCREEN_EVERY_MS = 250

/** How often the host's orders are looked for. */
const ORDERS_EVERY_MS = 100

/** How long after a stopped subagent's end what it reports may still begin a turn, and the longest a stop takes. */
const REPORTS_WITHIN_MS = 1_000
const STOP_WITHIN_MS = 5_000

/** How long the hook may take over one event before it counts as failed. */
const HOOK_DEADLINE_MS = 30_000

/** More than any answer of the hook's. */
const ANSWER_LIMIT = 64 * 1024

/** How many tool calls are remembered, of which only the running ones are asked about. */
const CALLS_KEPT = 500

/** How long after a turn's end a session rests: a message that waited begins the next one at once. */
const RESTS_AFTER_MS = 500

/** How many questions are remembered until OpenCode puts them to a person. */
const QUESTIONS_KEPT = 50

/** How often a marked session is looked at, in case the service closed it. */
const LOOK_EVERY_MS = 1_000

/** How long a message waits for Floti's tool servers, and how often they are looked at. */
const TOOLS_WITHIN_MS = 20_000
const TOOLS_EVERY_MS = 100

/** What OpenCode says of a server whose tools a request does not have. */
const ABSENT = new Set(['pending', 'failed', 'disabled', 'needs_auth'])

/** Where what must outlive a reload of the plugin is kept, as OpenCode loads it again when a config file changes. */
const KEPT = Symbol.for('floti.opencode')

/** A model of no provider: a request that is given it is not made. */
const NO_MODEL: Model = { providerID: 'floti', id: 'stopped' }

/** OpenCode's tools that ask for a folder outside the project, and then for what they do there. */
const ASK_AGAIN = new Set(['shell', 'read', 'write', 'edit', 'patch', 'glob', 'grep'])

/** OpenCode's other tools, which ask for themselves or act on nothing outside the session. */
const BUILT_IN = new Set([...ASK_AGAIN, 'webfetch', 'websearch', 'question', 'todowrite', 'skill', 'subagent', 'execute'])

/** The actions OpenCode asks for that are no tool's name. */
const OWN_ACTIONS = new Set([...BUILT_IN, 'external_directory'])

/** What a tool that names nothing is asked for on. */
const WHOLE: readonly string[] = ['*']

/** What a command line is made of where it is plain commands and nothing else: no quote, redirect, variable or group. */
const PLAIN = /^[\w\s./:=@+,;&|-]*$/

/** What begins a part of a command line that may run no command: a change of folder, a keyword, a declaration. */
const NO_COMMAND =
  /^(?:cd|chdir|popd|pushd|push-location|pop-location|set-location|if|then|else|elif|fi|for|foreach|while|until|do|done|case|esac|function|time|export|declare|local|readonly|typeset|unset|alias|set)$/i

// What is used of OpenCode's plugin API (its `@opencode/plugin/promise`).

export interface Model {
  providerID: string
  id: string
  variant?: string | undefined
}

/** A rule of OpenCode's own permissions, of which the last that matches holds. */
export interface Rule {
  action: string
  resource: string
  effect: 'allow' | 'ask' | 'deny'
}

export interface Session {
  id: string
  parentID?: string
  agent?: string
  model?: Model
  permissions?: readonly Rule[]
  metadata?: Record<string, unknown>
  location?: { directory: string }
  title?: string
  time?: { created?: unknown; updated?: unknown }
  /** What is undone, from that message on. */
  revert?: { messageID?: string }
}

export interface Evaluation {
  sessionID: string
  agent?: string
  action: string
  resources: readonly string[]
  metadata?: Record<string, unknown>
  source?: { id?: string; messageID?: string }
  /** What OpenCode's rules say, and where those ask, what the user has allowed for good in this project. */
  effect: 'allow' | 'ask' | 'deny'
  message?: string
}

/** A tool call about to run. */
export interface Calling {
  tool: string
  /** What it is, but for a server's tool that is called by its name though it is kept for scripts. */
  info?: { name?: string; description?: string; options?: { namespace?: string } }
  sessionID: string
  agent?: string
  messageID?: string
  id: string
  input: unknown
}

/** A tool call that has run, before the turn has its result. */
export interface CallEnd extends Calling {
  /** Whether a script made it. */
  codemode?: boolean
  status: 'completed' | 'error'
  result?: { metadata?: unknown }
}

export interface Tool {
  id: string
  options?: Record<string, unknown> | undefined
}

export interface Editor {
  list(): readonly Tool[]
  update(id: string, change: (tool: Tool) => void): void
}

export interface Happened {
  id?: string
  type: string
  /** When, in epoch milliseconds. */
  created?: number
  data?: Record<string, unknown>
}

export interface Prompted {
  sessionID: string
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
    reply(input: { sessionID: string; requestID: string; decision: 'once' | 'reject' }): Promise<unknown>
  }
  tool: {
    hook(name: 'execute.before', run: (event: Calling) => Promise<void>): Promise<unknown>
    /** The turn goes on once `run` is done. It must not reject. */
    hook(name: 'execute.after', run: (event: CallEnd) => Promise<void>): Promise<unknown>
    /** Changes its tools, each time it puts them together. */
    transform(change: (editor: Editor) => void): Promise<unknown>
  }
  mcp: { list(): Promise<{ data: readonly { name: string; status?: { status?: string } }[] }> }
  /** Its agents, where it tells of them, each with the model its definition names and the rules it works under. */
  agent?: { list(): Promise<{ data: readonly { id?: string; name?: string; model?: unknown; permissions?: readonly Rule[] }[] }> }
  command: { list(): Promise<{ data: readonly { name: string; description?: string }[] }> }
  model: { list(): Promise<{ data: readonly { providerID: string; id: string; limit?: { context?: number }; variants?: readonly { id: string }[] }[] }> }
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
    interrupt(input: { sessionID: string }): Promise<unknown>
    /** The messages since the last summary. */
    context(input: { sessionID: string }): Promise<unknown>
    /** Puts a text in the session for the model, of which the user sees `description`. It begins a turn unless `resume` is false. */
    synthetic(input: { sessionID: string; text: string; description: string; resume: false }): Promise<unknown>
  }
}

/** The file of a conversation. */
interface Chat {
  file: string
  /** Its first line, until something is said and the file begins. */
  header?: string | undefined
}

/** What Floti says of the launch. */
interface Launch {
  /** The launch folder. */
  folder: string
  sessionID: string
  /** The folder the chats are written to. */
  chats?: string | undefined
  /** The folder with the host's copies of past conversations. */
  conversations?: string | undefined
  /** Whether the session is one there was before. */
  reopened: boolean
  model?: { providerID: string; id: string } | undefined
  effort?: string | undefined
  /** Floti's own tool servers. */
  servers: string[]
  /** The tools the model is shown from the start, which it would otherwise have to search for in a script. */
  pinned: string[]
}

/** The server a tool is of, and its name there. */
interface Served {
  server: string
  name: string
}

/** What becomes of an action. */
export type Verdict = { answer: 'run' } | { answer: 'ask'; isByMode: boolean } | { answer: 'refuse'; reason: string }

/** A tool call, from before it runs. */
interface Call {
  tool: string
  input: unknown
  /** Where it is a server's. */
  served?: Served | undefined
  /** What runs its command. */
  shell?: string | undefined
  /** What becomes of it, where that is settled before it runs. */
  verdict?: Promise<Verdict>
  /** What a person has allowed of it before it ran, until OpenCode asks for that. */
  approved?: { action: string; resources: readonly string[] } | undefined
}

/** What a person is about to be asked. */
interface Question {
  event: Evaluation
  call?: Call | undefined
}

/** A stop under way. */
interface Stopping {
  /** When it is given up. */
  until: number
  /** Until when what a stopped subagent reports may begin a turn. */
  reports: number
}

/** A subagent's session. */
interface Child {
  parentID: string
  agent?: string | undefined
  /** Whether its task has come in, and with it its model. */
  begun: boolean
}

/** What outlives a reload. */
interface Kept {
  /** Whether the launch's session has been there in this process, so that it is not made again. */
  made: boolean
  /** Whether the launch's session has had a message. */
  begun: boolean
  /** The model its first message goes to, where Floti was told one or the session had one. */
  wanted?: Model | undefined
  /** The model of each session that has had a message, which is the only one its requests go to. */
  models: Map<string, Model>
  children: Map<string, Child>
  /** The messages that wait for their turn, by their ids. */
  waiting: Map<string, unknown>
  /** The name of the tool of each call that has not ended. */
  tools: Map<string, string>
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
          ...toldOf(call),
          ...more
        })
      )

    /** The tools of servers that have run, by the names OpenCode has for them. */
    const servedTools = new Map<string, Served>()
    /** Whose tool `tool` is, a server's, from its name alone. */
    const servedAs = async (tool: string): Promise<Served | undefined> => {
      const known = servedTools.get(tool)
      if (known !== undefined) return known
      const [space, another] = (await spaces(ctx)).filter((one) => tool.startsWith(`${one}_`))
      if (another !== undefined) throw new Error('two servers may have this tool')
      return space === undefined ? undefined : { server: space, name: tool.slice(space.length + 1) }
    }
    /** The same for a call. A tool that is described and has no namespace is a plugin's. */
    const servedIn = async ({ tool, info }: Calling): Promise<Served | undefined> => {
      if (info === undefined) return servedAs(tool)
      const space = info.options?.namespace
      if (space === undefined || !(await spaces(ctx)).includes(space)) return undefined
      const served = { server: space, name: info.name ?? tool }
      servedTools.set(tool, served)
      return served
    }

    /** The call an action names. */
    const namedIn = ({ sessionID, source }: Evaluation): Call | undefined =>
      source?.id === undefined ? undefined : calls.get(callKey(sessionID, source.id))
    /** The call an action is of. For a tool that a script runs, the one that is named is the script's. */
    const callOf = async (event: Evaluation): Promise<Call | undefined> => {
      const call = namedIn(event)
      if (OWN_ACTIONS.has(event.action) || call?.tool === event.action) return call
      const served = await servedAs(event.action)
      return served === undefined ? call : { tool: event.action, input: event.metadata?.input, served }
    }

    /** What becomes of an action OpenCode asks its permissions for. */
    const judge = async (event: Evaluation): Promise<Verdict> => {
      const call = namedIn(event)
      if (call?.approved !== undefined && covers(call.approved, event)) {
        call.approved = undefined
        return { answer: 'run' }
      }
      const decided = await call?.verdict
      if (decided !== undefined && event.action === call?.tool && (event.action === 'shell' || isWhole(event.resources))) {
        return decided
      }
      if (event.action === 'external_directory' && call !== undefined && ASK_AGAIN.has(call.tool)) {
        // What it does in that folder is asked for next, and decided then.
        return decided?.answer === 'refuse' ? decided : { answer: 'run' }
      }
      return decide(event.action, event.resources, await callOf(event), { metadata: event.metadata, callId: event.source?.id })
    }

    /** What OpenCode is about to ask a person, the latest first. */
    const questions: Question[] = []
    /** The requests the hook was told of, and not yet that they are answered: the session of each by its id. */
    const open = new Map<string, string>()

    await ctx.permission.hook('evaluate', async (event) => {
      const why = problem ?? held.get(event.sessionID)
      if (why !== undefined) {
        event.effect = 'deny'
        event.message = refusal(why)
        return
      }
      if (event.effect === 'deny') return
      const isAllowed = event.effect === 'allow'
      const verdict = await judge(event).catch((error: unknown) => unchecked(messageOf(error)))
      if (verdict.answer === 'refuse') {
        event.effect = 'deny'
        event.message = verdict.reason
      } else {
        // A rule that asks does so whatever OpenCode keeps.
        const mayBeSaved = isAllowed && verdict.answer === 'ask' && verdict.isByMode
        const runs = verdict.answer === 'run' || (mayBeSaved && isWhatItSays(event, namedIn(event)) && (await isSaved(ctx, event)))
        event.effect = runs ? 'allow' : 'ask'
        if (runs) return
        questions.unshift({ event, call: await callOf(event).catch(() => undefined) })
        questions.length = Math.min(questions.length, QUESTIONS_KEPT)
      }
    })

    const tellAnswered = (id: string): void => {
      if (open.delete(id)) void hook('answered', { id, running: running.size > 0 })
    }
    const refuse = (sessionID: string, requestID: string): void =>
      void ctx.permission.reply({ sessionID, requestID, decision: 'reject' }).catch(() => undefined)
    /** Tells the hook of a request OpenCode puts to a person, or has had an answer to. */
    const tellRequest = (type: string, data: Record<string, unknown>): void => {
      if (type === 'permission.replied') return tellAnswered(String(data.requestID))
      const { id, sessionID: asker, action, resources, source } = data as unknown as Evaluation & { id: string }
      const at = questions.findIndex(
        ({ event }) =>
          event.sessionID === asker &&
          event.action === action &&
          event.source?.id === source?.id &&
          String(event.resources) === String(resources)
      )
      const [asked] = at < 0 ? [] : questions.splice(at, 1)
      open.set(id, asker)
      void hook('asked', {
        id,
        asker,
        apart: asker !== shown || kept.children.has(asker),
        action,
        resources,
        metadata: asked?.event.metadata,
        ...toldOf(asked?.call)
      })
      if (stopping !== undefined) refuse(asker, id)
    }

    /** The stop the host has ordered, until all is still. */
    let stopping: Stopping | undefined
    const stopTurn = (sessionID: string): void => void ctx.session.interrupt({ sessionID }).catch(() => undefined)
    const endStop = (folder: string): void => {
      stopping = undefined
      rmSync(takenFile(folder, 'stop'), { force: true })
    }
    /** Does what the host has ordered since the last look. */
    const obey = (folder: string): void => {
      if (takeOrder(folder, 'stop') !== undefined) {
        stopping = { until: Date.now() + STOP_WITHIN_MS, reports: 0 }
        for (const [request, sessionID] of open) refuse(sessionID, request)
        for (const sessionID of new Set([...running, ...(shown === undefined ? [] : [shown])])) stopTurn(sessionID)
      } else if (stopping !== undefined) {
        const now = Date.now()
        if (now >= stopping.until || (running.size === 0 && now >= stopping.reports)) endStop(folder)
      }
      const answer = takeOrder(folder, 'answer')
      if (answer === undefined) return
      rmSync(takenFile(folder, 'answer'), { force: true })
      const { session, request, decision } = answer
      if (typeof session !== 'string' || typeof request !== 'string') return
      const reply = { sessionID: session, requestID: request, decision: decision === 'once' ? 'once' : 'reject' } as const
      ctx.permission.reply(reply).catch(() => undefined)
    }

    await ctx.tool.hook('execute.before', async (event) => {
      const why = problem ?? held.get(event.sessionID)
      if (why !== undefined) throw new Error(refusal(why))
      if (event.tool === 'subagent') {
        const given = record(event.input)
        const agent = typeof given?.agent === 'string' ? given.agent : undefined
        event.input = { ...given, model: nameOf(await subagentModel(event.sessionID, agent)) }
      }
      const call: Call = { tool: event.tool, input: event.input }
      if (!BUILT_IN.has(event.tool)) call.served = await servedIn(event)
      calls.set(callKey(event.sessionID, event.id), call)
      for (const [oldest] of calls) {
        if (calls.size <= CALLS_KEPT) break
        calls.delete(oldest)
      }

      const isCommand = event.tool === 'shell'
      if (!isCommand && (BUILT_IN.has(event.tool) || call.served !== undefined)) return
      const line = isCommand ? String(record(event.input)?.command ?? '') : ''
      const resources = isCommand ? [line] : WHOLE
      if (isCommand) call.shell = shellOf(event)
      call.verdict = decide(event.tool, resources, call, { callId: event.id })
      const verdict = await call.verdict
      if (verdict.answer === 'refuse') throw new Error(verdict.reason)
      if (verdict.answer === 'run' || (isCommand && isPlain(line))) return
      await ctx.permission.assert({
        sessionID: event.sessionID,
        agent: event.agent,
        action: event.tool,
        resources: [...resources],
        metadata: { input: event.input },
        source: { type: 'tool', messageID: event.messageID, id: event.id }
      })
      call.approved = { action: event.tool, resources }
    })

    /** The model of the launch's first message, which the screen has put on `now`. */
    const firstModel = (now: Model | undefined): Model | undefined => {
      const base = kept.wanted ?? now
      if (base === undefined) return undefined
      const wanted = withEffort(base, launch?.effort ?? kept.wanted?.variant)
      return now !== undefined && isOn(now, wanted) ? now : wanted
    }

    /** `model` without an effort it does not have, which leaves it its own. */
    const withOwnEffort = async (model: Model | undefined): Promise<Model | undefined> => {
      if (model?.variant === undefined) return model
      const listed = await ctx.model.list().catch(() => undefined)
      const variants = listed?.data.find(({ providerID, id }) => isSame({ providerID, id }, model))?.variants
      if (variants === undefined || variants.some(({ id }) => id === model.variant)) return model
      notices.push(`This model has no ${model.variant} effort, so it works with its own`)
      return withEffort(model, undefined)
    }

    /** The model a subagent `agent` of the session `parentID` works on. */
    const subagentModel = async (parentID: string, agent: string | undefined): Promise<Model> => {
      const model =
        (await definedModel(ctx, agent)) ?? kept.models.get(parentID) ?? (await sessionOf(ctx, parentID)).model
      if (model === undefined) throw new Error('the model of the session it works for is not known')
      return model
    }

    /**
     * The model `session` is to be on for the message that has come in: its
     * own, but for its first one here. The launch's first message may be in
     * another session than its own, as OpenCode begins one after a message that
     * was refused: what Floti chose goes for that one too.
     */
    const modelFor = async (session: Session): Promise<Model | undefined> => {
      const { id, parentID, model } = session
      if (parentID === undefined) {
        const isFirst = !kept.begun && (id === launch?.sessionID || launch?.model !== undefined)
        return isFirst ? withOwnEffort(firstModel(model)) : model
      }
      const child = kept.children.get(id) ?? { parentID, begun: false }
      kept.children.set(id, child)
      if (child.begun) return model
      const wanted = await subagentModel(parentID, session.agent ?? child.agent)
      return model !== undefined && isSame(model, wanted) ? model : wanted
    }

    /** What the session is told once it rests: in a turn, the model would answer it with one more request. */
    const notices: string[] = []
    /** The session whose turn ended last, and when, until something begins again. */
    let rested: { sessionID: string; at: number } | undefined
    /** Those of Floti's tool servers a message went out without, which the session is not told of yet, and those it is. */
    let missing: string[] = []
    let toldMissing: string[] = []
    /** The rest the servers were looked at in: OpenCode connects one again beside a request, so once is enough. */
    let looked: typeof rested
    const absentServers = async (): Promise<{ name: string; status?: { status?: string } }[]> => {
      const names = launch?.servers ?? []
      const { data } = await ctx.mcp.list()
      return data.filter(({ name, status }) => names.includes(name) && ABSENT.has(status?.status ?? ''))
    }
    /** Has the session told which servers are missing as it rests, and which are back that it was told of. */
    const lookForServers = async (rest: typeof rested): Promise<void> => {
      const absent = new Set((await absentServers()).map(({ name }) => name))
      if (rested !== rest || running.size > 0) return
      const gone = missing.filter((name) => absent.has(name))
      const back = toldMissing.filter((name) => !absent.has(name))
      missing = []
      toldMissing = [...toldMissing.filter((name) => absent.has(name)), ...gone]
      if (gone.length > 0) notices.push(`Floti's tools are missing: ${gone.join(', ')}`)
      if (back.length > 0) notices.push(`Floti's tools are back: ${back.join(', ')}`)
      tellNotices()
    }
    const tellNotices = (): void => {
      if (rested === undefined || running.size > 0 || Date.now() - rested.at < RESTS_AFTER_MS) return
      const { sessionID } = rested
      for (const text of notices.splice(0)) {
        void ctx.session.synthetic({ sessionID, text, description: text, resume: false }).catch(() => undefined)
      }
      if (looked === rested || missing.length + toldMissing.length === 0) return
      looked = rested
      // Where that cannot be seen, it is looked at in the next rest.
      void lookForServers(rested).catch(() => undefined)
    }
    /** Waits until none of Floti's tool servers is still starting, for as long as that may take. */
    const waitForTools = async (): Promise<void> => {
      const until = Date.now() + TOOLS_WITHIN_MS
      for (let looks = 0; (launch?.servers ?? []).length > 0; looks += 1) {
        const absent = await absentServers()
        if (Date.now() >= until || !absent.some(({ status }) => status?.status === 'pending')) {
          missing = absent.map(({ name }) => name)
          return
        }
        // Its turn has not begun, and the session is at work all the same.
        if (looks === 0) void hook('session', { running: true })
        await new Promise((later) => setTimeout(later, TOOLS_EVERY_MS))
      }
    }
    let tools: Promise<void> | undefined

    await ctx.session.hook('prompt', async (event) => {
      rested = undefined
      if (problem !== undefined) throw new Error(refusal(problem))
      try {
        const session = await sessionOf(ctx, event.sessionID)
        if (session.parentID === undefined) {
          await mark(ctx, session)
          marked.add(session.id)
        }
        const model = await modelFor(session)
        if (model !== undefined) {
          if (!isOn(session.model, model)) await ctx.session.switchModel({ sessionID: session.id, model })
          kept.models.set(session.id, model)
        }
        // Where that cannot be seen, the message is not held for it.
        await (tools ??= waitForTools().catch(() => undefined))
        if (session.parentID === undefined) kept.begun = true
        const child = kept.children.get(session.id)
        if (child !== undefined) child.begun = true
        held.delete(event.sessionID)
      } catch (error) {
        const why = `a message could not be made ready (${messageOf(error)})`
        held.set(event.sessionID, why)
        tellSession()
        throw new Error(refusal(why), { cause: error })
      }
    })

    await ctx.session.hook('experimental.model.resolve', (event) => {
      if (problem !== undefined || held.has(event.sessionID)) {
        event.model = NO_MODEL
        // It may have ended by itself.
        ctx.session.interrupt({ sessionID: event.sessionID }).catch(() => undefined)
        return
      }
      const { sessionID, kind } = event
      const own = kept.models.get(sessionID)
      if (kind !== 'primary') {
        const model = own ?? (sessionID === launch?.sessionID ? kept.wanted : undefined)
        // The turn beside it goes on: only this request is not made.
        if (model === undefined) event.model = NO_MODEL
        else if (!isSame(event.model, model)) event.model = { providerID: model.providerID, id: model.id }
        return
      }
      // OpenCode refuses a model of another provider here, and so sends nothing.
      const child = kept.children.get(sessionID)
      if (child !== undefined) event.model = own ?? kept.models.get(child.parentID) ?? NO_MODEL
      // A turn that no message began.
      else if (sessionID === launch?.sessionID && !kept.begun) event.model = firstModel(event.model) ?? event.model
      if (event.model !== NO_MODEL) kept.models.set(sessionID, plainly(event.model))
    })

    const pinned = launch?.pinned ?? []
    if (pinned.length > 0) {
      const pin = ctx.tool.transform((editor) => {
        for (const { id } of editor.list().filter((tool) => pinned.includes(tool.id))) {
          editor.update(id, (tool) => (tool.options = { ...tool.options, codemode: { pinned: true } }))
        }
      })
      // Without it the tool is found as every other.
      await pin.catch(() => undefined)
    }

    if (launch === undefined) {
      problem = 'its settings did not reach OpenCode'
      return () => undefined
    }
    const own = launch.sessionID
    const stop = new AbortController()
    const told: Told = { commands: [] }
    const keepNote = (): void => note(launch, problem, told)

    try {
      const session =
        launch.reopened || kept.made
          ? await sessionOf(ctx, own).catch((error: unknown) => {
              throw new Error(`OpenCode does not have this conversation (${messageOf(error)})`, { cause: error })
            })
          : await ctx.session.create({
              id: own,
              ...(launch.model && { model: withEffort(launch.model, launch.effort) }),
              metadata: marking(own),
              location: { directory: ctx.location.directory }
            })
      if (!kept.made) kept.wanted = wantedOf(launch, session.model && plainly(session.model))
      kept.made = true
      // One that Floti did not start is marked as its first message goes into it.
      if (!launch.reopened || record(session.metadata?.codemodeAgent) !== undefined) {
        await mark(ctx, session)
        marked.add(own)
      }
      problem = undefined
      // OpenCode sets a plugin up once for each folder it works in. One that is not
      // the session's keeps the rules there, and leaves the session to the other.
      if (session.location !== undefined && session.location.directory !== ctx.location.directory) return () => undefined
    } catch (error) {
      problem = `the session is not ready: ${messageOf(error)}`
    }
    keepNote()
    if (problem !== undefined) return () => undefined
    tellSession()

    /** The conversations whose files are kept, and the writing of them, one thing after another. */
    const chats = new Map<string, Chat>()
    let written: Promise<unknown> = Promise.resolve()
    /** Has `work` done after all before it. What it answers never rejects. */
    const write = (work: () => Promise<void> | void): Promise<unknown> => {
      written = written.then(work).catch(() => undefined)
      return written
    }
    const beginChat = (sessionID: string): void => {
      if (launch.chats === undefined || chats.has(sessionID) || !/^[\w-]+$/.test(sessionID)) return
      const chat: Chat = { file: join(launch.chats, `${sessionID}.jsonl`) }
      chats.set(sessionID, chat)
      void write(() => startChat(ctx, launch, sessionID, chat))
    }
    beginChat(own)

    /** One thing that happened in this process, in any session of it, the subagents' too. */
    const seen = async (event: Happened): Promise<void> => {
      const { type, data } = event
      const sessionID = typeof data?.sessionID === 'string' ? data.sessionID : undefined
      if (sessionID === undefined) return
      const chat = chats.get(sessionID)
      if (chat !== undefined) void write(() => tellChat(chat, kept, event))
      if (type === 'session.created' && typeof data?.parentID === 'string' && !kept.children.has(sessionID)) {
        const agent = typeof data.agent === 'string' ? data.agent : undefined
        kept.children.set(sessionID, { parentID: data.parentID, agent, begun: false })
      }
      if (type === 'permission.asked' || type === 'permission.replied') tellRequest(type, data ?? {})
      // The user goes on: what begins from here is theirs.
      if (stopping !== undefined && type === 'session.inbox.enqueued' && !kept.children.has(sessionID)) {
        if (record(data?.item)?.type === 'user') endStop(launch.folder)
      }
      if (type === 'session.execution.started') {
        running.add(sessionID)
        if (stopping !== undefined) stopTurn(sessionID)
        rested = undefined
      }
      const ended = /^session\.execution\.(?:succeeded|failed|interrupted)$/.test(type)
      if (ended) {
        running.delete(sessionID)
        // OpenCode says nothing of a request that went with its turn.
        for (const [request, asker] of open) if (asker === sessionID) tellAnswered(request)
        if (!kept.children.has(sessionID)) rested = { sessionID, at: Date.now() }
        if (stopping !== undefined && kept.children.has(sessionID)) stopping.reports = Date.now() + REPORTS_WITHIN_MS
      }
      if (sessionID !== shown) return
      if (type === 'session.execution.failed') void hook('failed', { message: messageIn(data?.error) })
      else if (ended || type === 'session.execution.started') tellSession()
      if (type === 'session.step.ended') {
        told.contextTokens = tokensIn(data?.tokens)
        const { model } = await sessionOf(ctx, sessionID)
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

    await ctx.tool.hook('execute.after', async (event) => {
      const chat = chats.get(event.sessionID)
      const line = leftRunning(event)
      if (chat !== undefined && line !== undefined) await write(() => addLine(chat, line))
    })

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
      // One the user opened there may be summed up before it has a message.
      const learn = async (): Promise<void> => {
        const { model, parentID } = await sessionOf(ctx, now)
        // A subagent's is in the chat of the session that started it.
        if (parentID === undefined) beginChat(now)
        if (model !== undefined && !kept.models.has(now)) kept.models.set(now, model)
      }
      void learn().catch(() => undefined)
    }, SCREEN_EVERY_MS)

    // Of a stop that a reload of the plugin cut off.
    endStop(launch.folder)
    const orders = setInterval(() => {
      obey(launch.folder)
      tellNotices()
    }, ORDERS_EVERY_MS)

    let looking = false
    const watch = setInterval(() => {
      if (looking) return
      looking = true
      const looks = [...marked].map(async (sessionID) => mark(ctx, await sessionOf(ctx, sessionID)))
      // A session that is gone, or one that cannot be read now: the next look comes soon.
      void Promise.allSettled(looks).then(() => (looking = false))
    }, LOOK_EVERY_MS)

    // Once OpenCode is done with setup: the commands come from its other plugins as well.
    setTimeout(() => void learnCommands().catch(() => undefined), 0)

    return () => {
      stop.abort()
      clearInterval(look)
      clearInterval(orders)
      clearInterval(watch)
    }
  }
}

/** What the hook is told of `call`. */
function toldOf(call: Call | undefined): object {
  return call === undefined ? {} : { call: { tool: call.tool, input: call.input, ...call.served }, shell: call.shell }
}

function takenFile(folder: string, order: string): string {
  return join(folder, `order-${order}.taken`)
}

/** Takes the host's `order`, if there is one: once it is renamed, the host knows that it is heard. */
function takeOrder(folder: string, order: string): Record<string, unknown> | undefined {
  const file = join(folder, `order-${order}.json`)
  if (!existsSync(file)) return undefined
  try {
    renameSync(file, takenFile(folder, order))
  } catch {
    // The host has taken it back.
    return undefined
  }
  try {
    return record(parsed(readFileSync(takenFile(folder, order), 'utf8'))) ?? {}
  } catch {
    return {}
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

/** The model the launch's first message goes to: Floti's choice, else the one a reopened session is on. */
function wantedOf(launch: Launch, stored: Model | undefined): Model | undefined {
  const before = launch.reopened ? stored : undefined
  const base = launch.model ?? before
  if (base === undefined) return undefined
  const isBefore = before !== undefined && isSame(base, before)
  return withEffort(base, launch.effort ?? (isBefore ? before.variant : undefined))
}

/** The model the definition of `agent` names, where OpenCode tells of it. Without it a subagent has its parent's. */
async function definedModel(ctx: OpenCode, agent: string | undefined): Promise<Model | undefined> {
  if (agent === undefined || ctx.agent === undefined) return undefined
  try {
    const { data } = await ctx.agent.list()
    return modelIn(data.find((one) => (one.id ?? one.name) === agent)?.model)
  } catch {
    return undefined
  }
}

/** A model as a definition names it: its parts, or `<provider>/<model>#<effort>`. */
function modelIn(named: unknown): Model | undefined {
  if (typeof named === 'string') {
    const [, providerID, id, variant] = /^([^/]+)\/([^#]+)(?:#(.+))?$/.exec(named) ?? []
    return providerID === undefined || id === undefined ? undefined : withEffort({ providerID, id }, variant)
  }
  const { providerID, id, variant } = record(named) ?? {}
  if (typeof providerID !== 'string' || typeof id !== 'string') return undefined
  return plainly({ providerID, id, variant: typeof variant === 'string' ? variant : undefined })
}

/** `model` as OpenCode's settings and tools name one. */
function nameOf({ providerID, id, variant }: Model): string {
  return `${providerID}/${id}${variant === undefined ? '' : `#${variant}`}`
}

function isSame(one: Model, other: Model): boolean {
  return one.providerID === other.providerID && one.id === other.id
}

/** Whether `now` is the model `wanted`, with its effort where it has one. */
function isOn(now: Model | undefined, wanted: Model): boolean {
  return now !== undefined && isSame(now, wanted) && (wanted.variant === undefined || now.variant === wanted.variant)
}

/** Session `sessionID`, its model as Floti names one. */
async function sessionOf(ctx: OpenCode, sessionID: string): Promise<Session> {
  const session = await ctx.session.get({ sessionID })
  return session.model === undefined ? session : { ...session, model: plainly(session.model) }
}

/** `model` without the `default` that OpenCode gives as the effort of one with none chosen, and takes from nobody. */
function plainly(model: Model): Model {
  return withEffort(model, model.variant === 'default' ? undefined : model.variant)
}

function withEffort(model: Model, effort: string | undefined): Model {
  return { providerID: model.providerID, id: model.id, ...(effort !== undefined && { variant: effort }) }
}

/** The namespaces of the tool servers, whose tools OpenCode asks for itself. */
async function spaces(ctx: OpenCode): Promise<string[]> {
  const { data } = await ctx.mcp.list()
  return data.map(({ name }) => name.replace(/[^A-Za-z0-9_-]/g, '_'))
}

/** The shell a command goes to, which OpenCode names in what it tells the model of the tool. */
function shellOf(event: Calling): string {
  const named = /Commands run on \S+ using (\S+)\./.exec(event.info?.description ?? '')?.[1]
  return named ?? (process.platform === 'win32' ? 'powershell' : 'sh')
}

/**
 * Whether `line` is plain commands, one after another, each of which OpenCode
 * asks for. Anything that takes a shell to read is not.
 */
export function isPlain(line: string): boolean {
  if (!PLAIN.test(line) || line.replaceAll('&&', '').includes('&')) return false
  return line.split(/&&|\|\||[;|\n]/).every((part) => {
    const first = /^\s*([A-Za-z][\w.-]*)(?=\s|$)/.exec(part)?.[1]
    return first !== undefined && !NO_COMMAND.test(first)
  })
}

/** A call's id is its session's own. */
function callKey(sessionID: string, id: string): string {
  return `${sessionID} ${id}`
}

/** Whether what `event` asks for says all that `call` does, which a command's parts do of a plain line alone. */
function isWhatItSays(event: Evaluation, call: Call | undefined): boolean {
  if (event.action !== 'shell') return true
  const line = call?.tool === 'shell' ? record(call.input)?.command : undefined
  return typeof line === 'string' && isPlain(line)
}

/**
 * Whether what OpenCode allows is what the user saved with "Always allow", and
 * not a rule of the agent's or the session's own: the launch's config asks
 * about everything, and what comes after that in the agent's rules is its own.
 */
async function isSaved(ctx: OpenCode, { sessionID, agent, action }: Evaluation): Promise<boolean> {
  try {
    const session = await ctx.session.get({ sessionID })
    const { data } = (await ctx.agent?.list()) ?? { data: [] }
    const rules = data.find(({ id }) => id !== undefined && id === (agent ?? session.agent))?.permissions ?? []
    const asks = rules.findLastIndex((rule) => rule.action === '*' && rule.resource === '*' && rule.effect === 'ask')
    const own = [...rules.slice(asks + 1), ...(session.permissions ?? [])]
    return asks >= 0 && !own.some((rule) => rule.effect === 'allow' && (rule.action === action || /[*?]/.test(rule.action)))
  } catch {
    return false
  }
}

function isWhole(resources: readonly string[]): boolean {
  return resources.length === 1 && resources[0] === WHOLE[0]
}

/** Whether what a person allowed is all that `event` asks for: of a command line, its parts. */
function covers(approved: { action: string; resources: readonly string[] }, event: Evaluation): boolean {
  const isIn = (text: string): boolean =>
    approved.resources.some((resource) => resource === text || (approved.action === 'shell' && resource.includes(text)))
  return approved.action === event.action && event.resources.length > 0 && event.resources.every((text) => text !== '' && isIn(text))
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

/** The refusal of what could not be decided. */
function unchecked(problem: string): Verdict {
  return { answer: 'refuse', reason: `Floti refused it: Floti could not check it, as ${problem}.` }
}

/** What becomes of an action the hook ended on as `ran` says: only an answer it knows lets it go on. */
function verdictOf(ran: Ran): Verdict {
  if ('problem' in ran) return unchecked(ran.problem)
  if (ran.code !== 0) return unchecked('its hook failed')
  const said = record(parsed(ran.out))
  switch (said?.answer) {
    case 'allow':
    case 'none':
      return { answer: 'run' }
    case 'ask':
      return { answer: 'ask', isByMode: said.by === 'mode' }
    case 'deny':
      return { answer: 'refuse', reason: typeof said.reason === 'string' ? said.reason : 'Floti refused it.' }
    default:
      return unchecked('its hook gave no answer')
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

/** Begins the file of a conversation with what was there: the host's copy, and what OpenCode has since the last summary. */
async function startChat(ctx: OpenCode, launch: Launch, sessionID: string, chat: Chat): Promise<void> {
  // The plugin was loaded again.
  if (existsSync(chat.file)) return
  const session = await sessionOf(ctx, sessionID).catch(() => undefined)
  const context = await ctx.session.context({ sessionID }).then(messagesIn, () => undefined)
  const copied = linesIn(copyOf(launch, sessionID))
  const isHeader = (line: string): boolean => line.startsWith('{"session":')
  // Without it the host does not take the file for the whole conversation.
  if (context !== undefined) chat.header = copied.find(isHeader) ?? (session && headerOf(session))

  const now = (context ?? []).map((message) => JSON.stringify({ message: lean(message) }))
  const isNow = new Set(now.map(messageOfLine))
  const isPast = (line: string): boolean => !isHeader(line) && !isNow.has(messageOfLine(line))
  const shown = copied.filter((line) => !line.startsWith(UNDONE)).filter(isPast)
  const hidden = copied.filter((line) => line.startsWith(UNDONE)).map(plainLine).filter(isPast)

  // OpenCode gives nothing from before its last summary, which the copy may not reach.
  const [first] = context ?? []
  const summary = record(first)
  const isGap = summary?.type === 'compaction' && !copied.some((line) => messageOfLine(plainLine(line)) === summary.id)
  const gap = isGap ? [JSON.stringify({ earlier: millis(record(summary.time)?.created) ?? Date.now() })] : []

  const there = [...shown, ...gap, ...now]
  const from = session?.revert?.messageID
  // What the copy has as undone is so still, or has gone for good.
  const all = from !== undefined && [...there, ...hidden].some((line) => messageOfLine(line) === from) ? [...there, ...hidden] : there
  // One in which nothing was said yet has no file.
  if (all.length === 0) return
  const lines = linesIn(undone([...(chat.header === undefined ? [] : [chat.header]), ...all], from))
  const whole = lines.map((line) => `${line}\n`).join('')
  await replace(chat.file, Buffer.byteLength(whole) > CHAT_LIMIT ? laterHalf(lines) : whole)
}

function messagesIn(given: unknown): unknown[] {
  const messages = Array.isArray(given) ? given : record(given)?.data
  return Array.isArray(messages) ? messages : []
}

/** What the first line of a conversation's file says of it. */
function headerOf({ id, title, location, time }: Session): string {
  const updated = millis(time?.updated) ?? Date.now()
  return JSON.stringify({ session: { id, title, directory: location?.directory, created: millis(time?.created), updated } })
}

/** A time as OpenCode gives one, a number or a date, in epoch milliseconds. */
function millis(time: unknown): number | undefined {
  const said = parsed(JSON.stringify(time) ?? '')
  const at = typeof said === 'string' ? Date.parse(said) : said
  return typeof at === 'number' && Number.isFinite(at) ? Math.max(0, Math.trunc(at)) : undefined
}

function copyOf({ conversations }: Launch, sessionID: string): string {
  try {
    return conversations === undefined ? '' : readFileSync(join(conversations, `${sessionID}.jsonl`), 'utf8')
  } catch {
    // There is none.
    return ''
  }
}

/** The line that says what a call left running in the background, if it did. */
function leftRunning({ tool, input, codemode, status, result }: CallEnd): object | undefined {
  const metadata = record(result?.metadata)
  // What a script calls is no call of the conversation's.
  if (codemode === true || status !== 'completed' || metadata?.status !== 'running') return undefined
  const { description, command } = record(input) ?? {}
  const { shellID, sessionID } = metadata
  const background = { name: tool, input: { description, command }, metadata: { status: 'running', shellID, sessionID } }
  return { background: lean(background), at: Date.now() }
}

/** Adds what happened to the file of its conversation. */
async function tellChat(chat: Chat, kept: Kept, { id, type, created, data = {} }: Happened): Promise<void> {
  const { file } = chat
  const call = callKey(String(data.assistantMessageID), String(data.id))
  let told = data
  switch (type) {
    case 'session.inbox.enqueued':
      kept.waiting.set(String(data.inboxID), data.item)
      return
    case 'session.inbox.cancelled':
      kept.waiting.delete(String(data.inboxID))
      return
    case 'session.inbox.delivered':
      told = { ...data, item: kept.waiting.get(String(data.inboxID)) }
      kept.waiting.delete(String(data.inboxID))
      break
    case 'session.tool.input.started':
      kept.tools.set(call, String(data.name))
      return
    case 'session.tool.called':
      told = { ...data, name: kept.tools.get(call) }
      kept.tools.delete(call)
      break
    case 'session.revert.staged':
      return replace(file, undone(linesOf(file), record(data.revert)?.messageID))
    case 'session.revert.cleared':
      return replace(file, undone(linesOf(file), undefined))
    case 'session.revert.committed': {
      const left = undone(linesOf(file), data.to)
      return replace(file, left.slice(0, startOf(left, UNDONE)))
    }
  }
  if (!CHATTED.has(type)) return
  await addLine(chat, { event: type, id, at: created ?? Date.now(), data: lean(told) })
}

async function addLine({ file, header }: Chat, line: object): Promise<void> {
  const begins = header === undefined || existsSync(file) ? '' : `${header}\n`
  appendFileSync(file, `${begins}${JSON.stringify(line)}\n`)
  if (statSync(file).size > CHAT_LIMIT) await replace(file, laterHalf(linesOf(file)))
}

function linesOf(file: string): string[] {
  return linesIn(readFileSync(file, 'utf8'))
}

function linesIn(text: string): string[] {
  return text.split('\n').filter((line) => line !== '')
}

/** `line` as it was before it was undone. */
function plainLine(line: string): string {
  return line.startsWith(UNDONE) ? line.slice(UNDONE.length, -1) : line
}

/** `lines` with those from the message `from` on as undone, and no other. */
function undone(lines: string[], from: unknown): string {
  const all = lines.map(plainLine)
  const at = from === undefined ? -1 : all.findIndex((line) => messageOfLine(line) === from)
  return all.map((line, n) => `${at < 0 || n < at ? line : `${UNDONE}${line}}`}\n`).join('')
}

/** Where the first line that begins with `begins` is in `text`, or its end. */
function startOf(text: string, begins: string): number {
  if (text.startsWith(begins)) return 0
  const at = text.indexOf(`\n${begins}`)
  return at < 0 ? text.length : at + 1
}

/** The message a line of a chat is about. */
function messageOfLine(line: string): unknown {
  const { message, data } = record(parsed(line)) ?? {}
  const told = record(data)
  return record(message)?.id ?? told?.inboxID ?? told?.assistantMessageID
}

/** The later half of `lines`, from where a message begins, after a line that says so. */
export function laterHalf(lines: string[]): string {
  let at = lines.length
  for (let size = 0; at > 0 && size < CHAT_LIMIT / 2; at -= 1) size += Buffer.byteLength(lines[at - 1] ?? '') + 1
  const begins = (line: string): boolean => /^\{(?:"message":|"event":"session\.(?:inbox\.delivered|step\.started)")/.test(line)
  const first = lines.findIndex((line, n) => n >= at && begins(line))
  const later = first < 0 ? [] : lines.slice(first)
  const { at: when, message } = record(parsed(later[0] ?? '')) ?? {}
  const earlier = when ?? record(record(message)?.time)?.created ?? Date.now()
  return [JSON.stringify({ earlier }), ...later].map((line) => `${line}\n`).join('')
}

/** The first `most` bytes of `text`, or fewer, so that no character is cut. */
function cut(text: string, most: number): string {
  if (text.length * 3 <= most) return text
  const bytes = Buffer.from(text)
  if (bytes.length <= most) return text
  let end = most
  while (end > 0 && ((bytes[end] ?? 0) & 0xc0) === 0x80) end -= 1
  return bytes.toString('utf8', 0, end)
}

/** `value` as a line keeps it: no picture, nothing of a provider's own, and no text longer than a chat shows. The host does the same for its copies. */
export function lean(value: unknown, name = ''): unknown {
  if (typeof value === 'string') return cut(value, name === 'text' || name === 'summary' ? SAID_LIMIT : TEXT_LIMIT)
  if (Array.isArray(value)) return value.map((item) => lean(item))
  const fields = record(value)
  if (fields === undefined) return value
  // Such as a date, which has a form of its own.
  if (typeof fields.toJSON === 'function') return value
  const isPicture = (key: string, held: unknown): boolean =>
    typeof held === 'string' && (key === 'data' || (key === 'uri' && held.startsWith('data:')))
  return Object.fromEntries(
    Object.entries(fields).flatMap(([key, held]) => (LEFT_OUT.has(key) || isPicture(key, held) ? [] : [[key, lean(held, key)]]))
  )
}

/** Writes `text` in place of `file`, whole or not at all, once nobody has it open. */
async function replace(file: string, text: string): Promise<void> {
  const temporary = `${file}.tmp`
  writeFileSync(temporary, text)
  for (let tries = 1; ; tries += 1) {
    try {
      return renameSync(temporary, file)
    } catch (error) {
      if (tries >= REPLACE_TRIES) {
        rmSync(temporary, { force: true })
        throw error
      }
      await new Promise((later) => setTimeout(later, REPLACE_EVERY_MS))
    }
  }
}

function refusal(problem: string): string {
  return `Floti stopped this, as ${problem}. Start the session again.`
}

function launchIn(options: unknown): Launch | undefined {
  const given = record(options)
  const { folder, sessionID, chats, conversations, reopened, model, effort, servers, pinned } = given ?? {}
  if (typeof folder !== 'string' || typeof sessionID !== 'string') return undefined
  const { providerID, id } = record(model) ?? {}
  return {
    folder,
    sessionID,
    chats: typeof chats === 'string' ? chats : undefined,
    conversations: typeof conversations === 'string' ? conversations : undefined,
    reopened: reopened === true,
    model: typeof providerID === 'string' && typeof id === 'string' ? { providerID, id } : undefined,
    effort: typeof effort === 'string' ? effort : undefined,
    servers: names(servers),
    pinned: names(pinned)
  }
}

function names(given: unknown): string[] {
  return Array.isArray(given) ? given.filter((name) => typeof name === 'string') : []
}

function keptHere(): Kept {
  const here = globalThis as { [KEPT]?: Kept }
  return (here[KEPT] ??= { made: false, begun: false, models: new Map(), children: new Map(), waiting: new Map(), tools: new Map() })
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
