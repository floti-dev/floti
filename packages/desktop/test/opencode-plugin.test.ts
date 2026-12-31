import { type EventEmitter } from 'node:events'
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import floti, {
  isPlain,
  laterHalf,
  lean,
  type CallEnd,
  type Calling,
  type Evaluation,
  type Happened,
  type Model,
  type OpenCode,
  type Prompted,
  type Resolving,
  type Session
} from '../../../crates/host/src/agent/opencode/plugin/index'
import screenPart from '../../../crates/host/src/agent/opencode/plugin/tui'

/**
 * Floti's OpenCode plugin, with OpenCode's API and `floti hook opencode` faked:
 * what it does with the session, the model and the tools, what it asks the
 * hook, and that nothing goes on when it cannot.
 */

const PLUGIN = join(__dirname, '../../../crates/host/src/agent/opencode/plugin')
const OWN = 'ses_own'
const CHOICE: Model = { providerID: 'standin', id: 'fast', variant: 'high' }
const ANOTHER: Model = { providerID: 'cloud', id: 'free' }
const MARK = { codemodeAgent: { childID: OWN, structured: false } }

type Told = Record<string, unknown>
/** What each run of the hook was told, and what it does: prints and ends with a code, or never ends. */
const hook = vi.hoisted(() => ({
  told: [] as Record<string, unknown>[],
  killed: 0,
  ends: (_: Record<string, unknown>): { out: string; code: number } | undefined => ({ out: '{"answer":"allow"}\n', code: 0 })
}))
vi.mock('node:child_process', async () => {
  const events = await import('node:events')
  return {
    spawn: (program: string, args: string[]) => {
      if (program !== '/a b/floti' || args.join(' ') !== 'hook opencode') throw new Error(`no ${program}`)
      const stdout = Object.assign(new events.EventEmitter(), { setEncoding: () => undefined })
      const child = Object.assign(new events.EventEmitter(), {
        stdout,
        kill: () => (hook.killed += 1),
        stdin: Object.assign(new events.EventEmitter(), {
          end: (text: string) => {
            const event = JSON.parse(text) as Record<string, unknown>
            hook.told.push(event)
            const ends = hook.ends(event)
            if (ends === undefined) return
            queueMicrotask(() => {
              stdout.emit('data', ends.out)
              child.emit('close', ends.code)
            })
          }
        })
      }) as EventEmitter
      return child
    }
  }
})
const answers = (answer: object): void => {
  hook.ends = () => ({ out: JSON.stringify(answer), code: 0 })
}
const asked = (): Told[] => hook.told.filter(({ event }) => event === 'evaluate')

interface Hooks {
  'execute.before': (event: Calling) => Promise<void>
  'execute.after': (event: CallEnd) => Promise<void>
  evaluate: (event: Evaluation) => Promise<void> | void
  prompt: (event: Prompted) => Promise<void> | void
  'experimental.model.resolve': (event: Resolving) => void
}

type Servers = Awaited<ReturnType<OpenCode['mcp']['list']>>['data']

/**
 * OpenCode with one session of the launch at most, which is there already when
 * `there` is given, and those of `others`.
 */
async function load(options: { there?: Partial<Session>; launch?: object | null; fails?: 'create' | 'update'; others?: Session[]; agents?: object[]; servers?: Servers; variants?: string[]; context?: object[] } = {}) {
  const folder = mkdtempSync(join(tmpdir(), 'floti opencode-'))
  let session: Session | undefined = options.there && { id: OWN, ...options.there }
  const others = new Map((options.others ?? []).map((other) => [other.id, other]))
  const found = (sessionID: string): Session => {
    const one = sessionID === OWN ? session : others.get(sessionID)
    if (one === undefined) throw new Error(`no session ${sessionID}`)
    return one
  }
  const hooks = {} as Hooks
  const register = (name: keyof Hooks, run: never): Promise<unknown> => {
    hooks[name] = run
    return Promise.resolve({})
  }
  const refused = (name: string): void => {
    if (options.fails === name) throw new Error(`no ${name}`)
  }
  const api = {
    create: vi.fn<OpenCode['session']['create']>(async (input) => {
      refused('create')
      return structuredClone((session ??= { ...input }))
    }),
    get: vi.fn<OpenCode['session']['get']>(async ({ sessionID }) => structuredClone(found(sessionID))),
    update: vi.fn<OpenCode['session']['update']>(async ({ sessionID, metadata }) => {
      refused('update')
      found(sessionID).metadata = metadata
    }),
    switchModel: vi.fn<OpenCode['session']['switchModel']>(async ({ sessionID, model }) => void (found(sessionID).model = model)),
    context: vi.fn<OpenCode['session']['context']>(async () => options.context ?? []),
    interrupt: vi.fn<OpenCode['session']['interrupt']>(async () => undefined),
    synthetic: vi.fn<OpenCode['session']['synthetic']>(async () => undefined)
  }
  const servers = vi.fn<OpenCode['mcp']['list']>(async () => ({ data: options.servers ?? [{ name: 'my server' }] }))
  const happened: Happened[] = []
  const transform = vi.fn<OpenCode['tool']['transform']>(async () => undefined)
  let wake: () => void = () => undefined
  const assert = vi.fn<OpenCode['permission']['assert']>(async () => undefined)
  const reply = vi.fn<OpenCode['permission']['reply']>(async () => undefined)
  const ctx = {
    options:
      options.launch === undefined
        ? { folder, sessionID: OWN, model: { providerID: 'standin', id: 'fast' }, effort: 'high' }
        : options.launch && { folder, sessionID: OWN, ...options.launch },
    location: { directory: '/work' },
    permission: { hook: register, assert, reply },
    tool: { hook: register, transform },
    mcp: { list: servers },
    command: { list: async () => ({ data: [{ name: 'review', description: 'Review it', template: 'x' }] }) },
    ...(options.agents && { agent: { list: async () => ({ data: options.agents }) } }),
    model: { list: async () => ({ data: [{ ...CHOICE, limit: { context: 1000 }, ...(options.variants && { variants: options.variants.map((id) => ({ id })) }) }] }) },
    event: {
      async *subscribe({ signal }: { signal: AbortSignal }) {
        while (!signal.aborted) {
          const next = happened.shift()
          if (next === undefined) await new Promise<void>((woken) => (wake = woken))
          else yield next
        }
      }
    },
    session: { hook: register, ...api }
  } as unknown as OpenCode
  const start = async (): Promise<void> => void unload.push(await floti.setup(ctx))
  return {
    api,
    folder,
    start,
    session: () => session!,
    assert,
    reply,
    transform,
    servers,
    /** Has the host order `name`, and lets the plugin look once. */
    ordered: async (name: string, order: object = {}) => {
      writeFileSync(join(folder, `order-${name}.json`), JSON.stringify(order))
      await vi.advanceTimersByTimeAsync(100)
      expect(existsSync(join(folder, `order-${name}.json`))).toBe(false)
    },
    /** Whether the host still waits for the stop it ordered. */
    isStopping: () => existsSync(join(folder, 'order-stop.taken')),
    /** Has OpenCode tell of `type`, and waits until the plugin has dealt with it. */
    tells: async (type: string, data: object = {}) => {
      happened.push({ type, data: { sessionID: OWN, ...data } })
      wake()
      await vi.advanceTimersByTimeAsync(0)
    },
    /** A call about to run, which it answers as the hook left it. */
    calls: async (tool: string, input: unknown, more: Partial<Calling> = {}) => {
      const event: Calling = { tool, input, sessionID: OWN, agent: 'build', messageID: 'msg_1', id: 'call_1', ...more }
      await hooks['execute.before'](event)
      return event
    },
    /** A call that has run, up to where OpenCode lets the turn go on. */
    ends: (tool: string, input: unknown, metadata: object, more: Partial<CallEnd> = {}): Promise<void> =>
      hooks['execute.after']({ tool, input, sessionID: OWN, id: 'call_1', status: 'completed', result: { metadata }, ...more }),
    evaluate: async (effect: Evaluation['effect'], sessionID = OWN, more: Partial<Evaluation> = {}) => {
      const event: Evaluation = { sessionID, action: 'webfetch', resources: ['https://example.com'], effect, ...more }
      await hooks.evaluate(event)
      return event
    },
    /** A message, which the screen puts `model` on first. */
    says: async (model: Model | undefined, sessionID = OWN) => {
      if (model !== undefined) found(sessionID).model = model
      await hooks.prompt({ sessionID })
      return found(sessionID).model
    },
    resolve: (model: Model, kind: Resolving['kind'] = 'primary', sessionID = OWN) => {
      const event: Resolving = { sessionID, kind, model }
      hooks['experimental.model.resolve'](event)
      return event.model
    },
    note: () => JSON.parse(readFileSync(join(folder, 'opencode.json'), 'utf8')) as Record<string, unknown>
  }
}

const unload: (() => void)[] = []
const CHILD: Session = { id: 'ses_child', parentID: OWN, agent: 'explore', model: ANOTHER }

beforeEach(() => {
  vi.useFakeTimers()
  vi.stubEnv('FLOTI_OPENCODE_HOOK', '/a b/floti')
  hook.told.length = 0
  hook.killed = 0
  answers({ answer: 'allow' })
})
afterEach(() => {
  for (const end of unload.splice(0)) end()
  Reflect.deleteProperty(globalThis, Symbol.for('floti.opencode'))
  vi.unstubAllEnvs()
  vi.useRealTimers()
})

describe('the OpenCode plugin', () => {
  it('is TypeScript that erases, on Node’s own modules alone', () => {
    for (const name of ['index.ts', 'tui.ts']) {
      const source = readFileSync(join(PLUGIN, name), 'utf8')
      expect(() => stripTypeScriptTypes(source)).not.toThrow()
      for (const [, from] of source.matchAll(/^import .* from '(.*)'$/gm)) expect(from).toMatch(/^node:/)
    }
  })

  it('makes the session under the launch’s id, marked and on its model', async () => {
    const code = await load()
    await code.start()
    expect(code.api.create).toHaveBeenCalledWith({
      id: OWN,
      model: CHOICE,
      metadata: MARK,
      location: { directory: '/work' }
    })
    expect(code.note()).toMatchObject({ version: 1, sessionId: OWN, problem: null })
  })

  it('opens a session the service closed, as it starts and while it runs', async () => {
    const closed = { codemodeAgent: { ...MARK.codemodeAgent, closed: true }, users: 1 }
    const code = await load({ there: { metadata: closed } })
    await code.start()
    expect(code.session().metadata).toEqual({ ...MARK, users: 1 })

    code.session().metadata = closed
    await vi.advanceTimersByTimeAsync(1_000)
    expect(code.session().metadata).toEqual({ ...MARK, users: 1 })
    await vi.advanceTimersByTimeAsync(3_000)
    expect(code.api.update).toHaveBeenCalledTimes(2)
  })

  it('puts the first message on the launch’s model, and lets a later choice stand', async () => {
    const code = await load()
    await code.start()
    expect(await code.says(ANOTHER)).toEqual(CHOICE)
    expect(await code.says(ANOTHER)).toEqual(ANOTHER)
    expect(await code.says({ ...CHOICE, variant: 'low' })).toEqual({ ...CHOICE, variant: 'low' })
  })

  it.each([
    ['its own model and effort', {}, CHOICE],
    ['Floti’s choice', { model: { providerID: 'local', id: 'small' }, effort: 'low' }, { providerID: 'local', id: 'small', variant: 'low' }],
    ['its own model with Floti’s effort', { effort: 'low' }, { ...CHOICE, variant: 'low' }]
  ])('puts the first message of a reopened session on %s, and lets a later choice stand', async (_, launch, wanted) => {
    const code = await load({ there: { metadata: MARK, model: CHOICE }, launch: { reopened: true, ...launch } })
    await code.start()
    expect(code.resolve(ANOTHER)).toEqual(wanted)
    expect(await code.says(ANOTHER)).toEqual(wanted)
    expect(await code.says(ANOTHER)).toEqual(ANOTHER)
    expect(code.api.create).not.toHaveBeenCalled()
  })

  it('makes no session in place of one to reopen that is not there', async () => {
    const code = await load({ launch: { reopened: true } })
    await code.start()
    expect(code.api.create).not.toHaveBeenCalled()
    expect(code.note()['problem']).toContain('OpenCode does not have this conversation')
    await expect(code.says(undefined)).rejects.toThrow('Floti stopped this')
  })

  it('makes its session once, though it is loaded again', async () => {
    const code = await load()
    await code.start()
    await code.says(ANOTHER)
    await code.start()
    expect(code.api.create).toHaveBeenCalledTimes(1)
    expect(await code.says(ANOTHER)).toEqual(ANOTHER)
  })

  it('leaves a model its own effort where it does not have the one chosen, and says so', async () => {
    const has = await load({ variants: ['low', 'high'] })
    await has.start()
    expect(await has.says(ANOTHER)).toEqual(CHOICE)

    const code = await load({ variants: ['low'], launch: { model: { providerID: 'standin', id: 'fast' }, effort: 'high' } })
    Reflect.deleteProperty(globalThis, Symbol.for('floti.opencode'))
    await code.start()
    expect(await code.says(ANOTHER)).toEqual({ providerID: CHOICE.providerID, id: CHOICE.id })
    await code.tells('session.execution.started')
    await code.tells('session.execution.succeeded')
    await vi.advanceTimersByTimeAsync(1_000)
    expect(code.api.synthetic).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ description: 'This model has no high effort, so it works with its own', resume: false })
    )
  })

  it('takes the effort OpenCode calls default for none', async () => {
    const plain = { providerID: 'standin', id: 'fast' }
    const code = await load({ variants: ['low'], launch: { model: plain } })
    await code.start()
    await code.says({ ...plain, variant: 'default' })
    await code.tells('session.execution.started')
    expect((await code.calls('subagent', { agent: 'explore' })).input).toMatchObject({ model: 'standin/fast' })
    await code.tells('session.execution.succeeded')
    await vi.advanceTimersByTimeAsync(1_000)
    expect(code.api.synthetic).not.toHaveBeenCalled()
  })

  it('leaves the model alone where Floti was told none', async () => {
    const code = await load({ launch: {} })
    await code.start()
    expect(await code.says(ANOTHER)).toEqual(ANOTHER)
    expect(code.resolve(ANOTHER)).toEqual(ANOTHER)
    expect(code.api.switchModel).not.toHaveBeenCalled()
  })

  it('gives a turn no message began the launch’s model', async () => {
    const code = await load()
    await code.start()
    expect(code.resolve(ANOTHER)).toEqual(CHOICE)
    await code.says(CHOICE)
    expect(code.resolve(ANOTHER)).toEqual(ANOTHER)
  })

  it('has titles and summaries made by the session’s own model, and by none where that is not known', async () => {
    const code = await load()
    await code.start()
    const { providerID, id } = CHOICE
    for (const kind of ['title', 'compaction', 'generate'] as const) {
      expect(code.resolve(ANOTHER, kind)).toEqual({ providerID, id })
      expect(code.resolve({ providerID, id }, kind)).toEqual({ providerID, id })
      expect(code.resolve(ANOTHER, kind, 'ses_unknown').providerID).toBe('floti')
    }
    expect(code.api.interrupt).not.toHaveBeenCalled()
    await code.says(CHOICE)
    await code.says(ANOTHER)
    expect(code.resolve(CHOICE, 'title')).toEqual(ANOTHER)
  })

  it('has a subagent work on the model of the session it works for', async () => {
    const code = await load({ others: [structuredClone(CHILD)] })
    await code.start()
    await code.says(ANOTHER)
    await code.tells('session.created', { sessionID: CHILD.id, parentID: OWN, agent: 'explore' })
    expect(code.resolve(ANOTHER, 'primary', CHILD.id)).toEqual(CHOICE)
    expect(await code.says(undefined, CHILD.id)).toEqual(CHOICE)
    expect(code.resolve(ANOTHER, 'primary', CHILD.id)).toEqual(CHOICE)
    expect(code.resolve(ANOTHER, 'title', CHILD.id)).toMatchObject({ id: CHOICE.id })
    // What the user picks in it later is theirs.
    expect(await code.says(ANOTHER, CHILD.id)).toEqual(ANOTHER)
    expect(code.resolve(ANOTHER, 'primary', CHILD.id)).toEqual(ANOTHER)
  })

  it.each([
    ['in parts', { id: 'explore', model: { providerID: 'local', id: 'a/b', variant: 'low' } }],
    ['as text', { name: 'explore', model: 'local/a/b#low' }]
  ])('has a subagent work on the model its definition names, %s', async (_, agent) => {
    const code = await load({ others: [structuredClone(CHILD)], agents: [{ id: 'build' }, agent] })
    await code.start()
    await code.says(ANOTHER)
    const { input } = await code.calls('subagent', { agent: 'explore', model: 'cloud/free' })
    expect(input).toEqual({ agent: 'explore', model: 'local/a/b#low' })
    expect(await code.says(undefined, CHILD.id)).toEqual({ providerID: 'local', id: 'a/b', variant: 'low' })
  })

  it('has a subagent begin on the model of its session, whatever the call asks for', async () => {
    const code = await load()
    await code.start()
    await code.says(ANOTHER)
    const { input } = await code.calls('subagent', { agent: 'explore', prompt: 'look', model: 'cloud/free' })
    expect(input).toEqual({ agent: 'explore', prompt: 'look', model: 'standin/fast#high' })
    await code.says(ANOTHER)
    expect((await code.calls('subagent', {})).input).toEqual({ model: 'cloud/free' })
  })

  it('puts the first message on Floti’s choice in a session OpenCode began in place of the launch’s', async () => {
    const other: Session = { id: 'ses_other' }
    const code = await load({ others: [other] })
    await code.start()
    code.api.switchModel.mockRejectedValueOnce(new Error('no'))
    await expect(code.says(ANOTHER)).rejects.toThrow()
    expect(await code.says(ANOTHER, other.id)).toEqual(CHOICE)
    expect(await code.says(ANOTHER, other.id)).toEqual(ANOTHER)
  })

  describe('while Floti’s tool servers start', () => {
    const launch = { servers: ['floti-a', 'floti-b'] }
    const state = (a: string, b: string, theirs = 'pending'): Servers =>
      Object.entries({ 'floti-a': a, 'floti-b': b, theirs }).map(([name, status]) => ({ name, status: { status } }))

    it('holds the first message until they are there, and no longer', async () => {
      const code = await load({ launch, servers: state('connected', 'pending') })
      await code.start()
      let sent = false
      const said = code.says(CHOICE).then(() => (sent = true))
      await vi.advanceTimersByTimeAsync(5_000)
      expect(sent).toBe(false)
      expect(hook.told.at(-1)).toMatchObject({ event: 'session', running: true })
      code.servers.mockResolvedValue({ data: state('connected', 'connected') })
      await vi.advanceTimersByTimeAsync(100)
      await said
      await code.tells('session.execution.started')
      await code.tells('session.execution.succeeded')
      await vi.advanceTimersByTimeAsync(1_000)
      expect(code.api.synthetic).not.toHaveBeenCalled()
    })

    it('goes on without one after 20 s, and says so once the session rests', async () => {
      const code = await load({ launch, servers: state('failed', 'pending') })
      await code.start()
      const said = code.says(CHOICE)
      await vi.advanceTimersByTimeAsync(20_000)
      await said
      await code.tells('session.execution.started')
      await vi.advanceTimersByTimeAsync(1_000)
      // One that waited begins at once.
      await code.tells('session.execution.succeeded')
      await code.says(CHOICE)
      await code.tells('session.execution.started')
      await vi.advanceTimersByTimeAsync(1_000)
      expect(code.api.synthetic).not.toHaveBeenCalled()
      await code.tells('session.execution.succeeded')
      await vi.advanceTimersByTimeAsync(1_000)
      const notice = 'Floti\'s tools are missing: floti-a, floti-b'
      expect(code.api.synthetic).toHaveBeenCalledExactlyOnceWith({ sessionID: OWN, text: notice, description: notice, resume: false })
    })

    it('says what is so as the session rests, and once more when a missing one is back', async () => {
      const code = await load({ launch, servers: state('failed', 'failed') })
      await code.start()
      const turn = async (servers: Servers): Promise<unknown[]> => {
        code.api.synthetic.mockClear()
        await code.says(CHOICE)
        await code.tells('session.execution.started')
        code.servers.mockResolvedValue({ data: servers })
        await code.tells('session.execution.succeeded')
        await vi.advanceTimersByTimeAsync(1_000)
        return code.api.synthetic.mock.calls.map(([{ text }]) => text)
      }
      expect(await turn(state('connected', 'failed'))).toEqual(['Floti\'s tools are missing: floti-b'])
      expect(await turn(state('connected', 'failed'))).toEqual([])
      expect(await turn(state('connected', 'connected'))).toEqual(['Floti\'s tools are back: floti-b'])
      expect(await turn(state('connected', 'connected'))).toEqual([])
    })
  })

  it.each([
    ['the session cannot be made', { fails: 'create' as const }],
    ['the session cannot be marked', { fails: 'update' as const, there: {} }],
    ['its options did not arrive', { launch: null }]
  ])('lets no message, tool or request through when %s', async (_, options) => {
    const code = await load(options)
    await code.start()
    await expect(code.says(undefined)).rejects.toThrow('Floti stopped this')
    await expect(code.calls('read', { path: 'a' })).rejects.toThrow('Floti stopped this')
    expect(hook.told).toEqual([])
    expect(await code.evaluate('allow')).toMatchObject({ effect: 'deny', message: expect.stringContaining('Floti') as string })
    expect(code.resolve(CHOICE).providerID).toBe('floti')
    expect(code.api.interrupt).toHaveBeenCalledWith({ sessionID: OWN })
  })

  it('holds a session whose model could not be set, though its turn begins, until a message can go out', async () => {
    const code = await load()
    await code.start()
    code.api.switchModel.mockRejectedValueOnce(new Error('no such model'))
    await expect(code.says(ANOTHER)).rejects.toThrow('no such model')
    expect(code.resolve(ANOTHER).providerID).toBe('floti')
    expect(code.api.interrupt).toHaveBeenCalledWith({ sessionID: OWN })
    expect((await code.evaluate('ask')).effect).toBe('deny')
    expect((await code.evaluate('ask', 'ses_other')).effect).toBe('allow')

    expect(await code.says(ANOTHER)).toEqual(CHOICE)
    expect(code.resolve(CHOICE)).toEqual(CHOICE)
    expect((await code.evaluate('ask')).effect).toBe('allow')
  })
})

describe('the rules in OpenCode', () => {
  it.each([
    [{ answer: 'allow' }, { effect: 'allow' }],
    [{ answer: 'none' }, { effect: 'allow' }],
    [{ answer: 'ask' }, { effect: 'ask' }],
    [{ answer: 'deny', reason: 'a rule says no' }, { effect: 'deny', message: 'a rule says no' }]
  ])('answers what the hook does: %o', async (answer, becomes) => {
    const code = await load()
    await code.start()
    answers(answer)
    for (const [sessionID, effect] of [[OWN, 'ask'], ['ses_child', 'allow']] as const) {
      expect(await code.evaluate(effect, sessionID)).toMatchObject(becomes)
    }
    expect(asked()).toHaveLength(2)
    expect(asked()[1]).toMatchObject({
      action: 'webfetch',
      resources: ['https://example.com'],
      cwd: '/work',
      pid: process.pid,
      sessionId: OWN
    })
  })

  describe('what the user allowed for good in OpenCode', () => {
    const ASKS = { action: '*', resource: '*', effect: 'ask' }
    const ALLOWS = { action: '*', resource: '*', effect: 'allow' }
    const theirs = { agent: 'build', action: 'shell', resources: ['npm test'], source: { id: 'call_1' } }

    it('is not asked again, but for a line its parts do not tell', async () => {
      const code = await load({ agents: [{ id: 'build', permissions: [ALLOWS, ASKS, { ...ALLOWS, effect: 'deny', action: 'edit' }] }] })
      await code.start()
      answers({ answer: 'ask', by: 'mode' })
      await code.calls('shell', { command: 'npm test' })
      expect((await code.evaluate('allow', OWN, theirs)).effect).toBe('allow')
      expect((await code.evaluate('ask', OWN, theirs)).effect).toBe('ask')
      expect((await code.evaluate('allow', OWN, { ...theirs, source: { id: 'call_9' } })).effect).toBe('ask')
      await code.calls('shell', { command: 'npm test > a' }, { id: 'call_2' })
      code.assert.mockClear()
      const line = { ...theirs, resources: ['npm test > a'], source: { id: 'call_2' } }
      await code.evaluate('ask', OWN, line)
      expect((await code.evaluate('allow', OWN, line)).effect).toBe('ask')
    })

    it('is asked all the same where a rule of Floti’s asks', async () => {
      const code = await load({ agents: [{ id: 'build', permissions: [ASKS] }] })
      await code.start()
      answers({ answer: 'ask' })
      await code.calls('shell', { command: 'npm test' })
      expect((await code.evaluate('allow', OWN, theirs)).effect).toBe('ask')
    })

    it('stands over no refusal of Floti’s', async () => {
      const code = await load({ agents: [{ id: 'build', permissions: [ASKS] }] })
      await code.start()
      answers({ answer: 'deny', reason: 'a rule says no' })
      expect(await code.evaluate('allow', OWN, { agent: 'build' })).toMatchObject({ effect: 'deny', message: 'a rule says no' })
    })

    it.each([
      ['an agent’s own rule', [ASKS, { ...ALLOWS, action: 'web*' }], undefined],
      ['a session’s own rule', [ASKS], [{ ...ALLOWS, action: 'webfetch' }]],
      ['rules without the launch’s', [ALLOWS], undefined]
    ])('is not taken from %s', async (_, permissions, own) => {
      const code = await load({ agents: [{ id: 'build', permissions }], others: [{ ...CHILD, permissions: own } as Session] })
      await code.start()
      answers({ answer: 'ask', by: 'mode' })
      expect((await code.evaluate('allow', CHILD.id, { agent: 'build' })).effect).toBe('ask')
    })
  })

  it('leaves a refusal of OpenCode’s own as it is', async () => {
    const code = await load()
    await code.start()
    expect((await code.evaluate('deny')).effect).toBe('deny')
    expect(asked()).toEqual([])
  })

  it.each([
    ['fails', { out: '{"answer":"allow"}', code: 1 }],
    ['says nothing', { out: '', code: 0 }],
    ['says something else', { out: '{"answer":"yes"}', code: 0 }]
  ])('refuses where the hook %s', async (_, ends) => {
    const code = await load()
    await code.start()
    hook.ends = () => ends
    expect(await code.evaluate('allow')).toMatchObject({
      effect: 'deny',
      message: expect.stringContaining('could not check it') as string
    })
  })

  it('refuses where the hook is not there or does not answer in time', async () => {
    const code = await load()
    await code.start()
    hook.ends = () => undefined
    const late = code.evaluate('allow')
    await vi.advanceTimersByTimeAsync(30_000)
    expect(await late).toMatchObject({ effect: 'deny', message: expect.stringContaining('in time') as string })
    expect(hook.killed).toBe(1)

    vi.stubEnv('FLOTI_OPENCODE_HOOK', '')
    const without = await load()
    await without.start()
    expect((await without.evaluate('allow')).effect).toBe('deny')
  })

  it('has a command decided once, by its whole line and the shell that runs it', async () => {
    const code = await load()
    await code.start()
    answers({ answer: 'ask' })
    const input = { command: 'make all' }
    await code.calls('shell', input, { info: { description: 'Runs it. Commands run on Windows using pwsh. Quote paths.' } })
    const source = { id: 'call_1' }
    const outside = await code.evaluate('ask', OWN, { action: 'external_directory', resources: ['C:/x/*'], source })
    expect(outside.effect).toBe('allow')
    expect((await code.evaluate('ask', OWN, { action: 'shell', resources: ['make all'], source })).effect).toBe('ask')
    expect(asked()).toHaveLength(1)
    expect(asked()[0]).toMatchObject({ action: 'shell', shell: 'pwsh', call: { tool: 'shell', input } })
    expect(code.assert).not.toHaveBeenCalled()
  })

  it('stops a command that is refused before it runs, with the reason', async () => {
    const code = await load()
    await code.start()
    answers({ answer: 'deny', reason: 'a rule says no' })
    await expect(code.calls('shell', { command: 'rm x' })).rejects.toThrow('a rule says no')
  })

  it('asks for a command line that is more than plain commands as a whole, and only once', async () => {
    const code = await load()
    await code.start()
    answers({ answer: 'ask' })
    const line = 'echo "a && make" > notes.txt'
    await code.calls('shell', { command: line })
    expect(code.assert).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ action: 'shell', resources: [line], source: { type: 'tool', messageID: 'msg_1', id: 'call_1' } })
    )
    const theirs = { action: 'shell', resources: ['echo "a && make"'], source: { id: 'call_1' } }
    // The yes is to this call, to what it says, and for once.
    expect((await code.evaluate('ask', 'ses_child', theirs)).effect).toBe('ask')
    expect((await code.evaluate('ask', OWN, { ...theirs, source: { id: 'call_9' } })).effect).toBe('ask')
    expect((await code.evaluate('ask', OWN, { ...theirs, action: 'webfetch' })).effect).toBe('ask')
    expect((await code.evaluate('ask', OWN, { ...theirs, resources: ['make', 'rm x'] })).effect).toBe('ask')
    expect((await code.evaluate('ask', OWN, theirs)).effect).toBe('allow')
    expect((await code.evaluate('ask', OWN, theirs)).effect).toBe('ask')

    code.assert.mockRejectedValueOnce(new Error('rejected'))
    await expect(code.calls('shell', { command: 'cd x' }, { id: 'call_2' })).rejects.toThrow('rejected')
    const refused = await code.evaluate('ask', OWN, { action: 'shell', source: { id: 'call_2' } })
    expect(refused.effect).toBe('ask')
  })

  it.each([
    ['ls', true],
    ['git status | head -5; make a/b.c && npm test', true],
    ['cd x && npm test', false],
    ['cd x', false],
    ['ls > a', false],
    ['A=1 make', false],
    ['if make', false],
    ['echo "a; b"', false],
    ["echo 'a'", false],
    ['echo a\\ b', false],
    ['echo $(make)', false],
    ['echo `make`', false],
    ['make & rm x', false],
    ['make;', false],
    ['# nothing', false],
    ['', false]
  ])('tells whether %o is plain commands: %o', (line, plain) => {
    expect(isPlain(line)).toBe(plain)
  })

  it('asks for a tool of another plugin, and leaves a server’s to OpenCode’s own question', async () => {
    const code = await load()
    await code.start()
    answers({ answer: 'ask' })
    await code.calls('deploy', { to: 'x' }, { info: { name: 'deploy', options: {} } })
    expect(code.assert).toHaveBeenCalledTimes(1)
    expect(asked()).toHaveLength(1)
    // Another thing it asks for itself is decided for itself.
    await code.evaluate('ask', OWN, { action: 'deploy', resources: ['production'], source: { id: 'call_1' } })
    expect(asked()).toHaveLength(2)
    hook.told.length = 0

    const info = { name: 'look_up', options: { namespace: 'my_server' } }
    await code.calls('my_server_look_up', { q: 'x' }, { id: 'call_2', info })
    expect(code.assert).toHaveBeenCalledTimes(1)
    await code.evaluate('ask', OWN, { action: 'my_server_look_up', resources: ['*'], source: { id: 'call_2' } })
    expect(asked()[0]).toMatchObject({ call: { server: 'my_server', name: 'look_up', input: { q: 'x' } } })
  })

  it('decides each tool a script runs by itself, by the server and tool its action names', async () => {
    const code = await load({ servers: [{ name: 'floti-agents' }, { name: 'floti' }] })
    await code.start()
    answers({ answer: 'ask' })
    await code.calls('execute', { code: '…' }, { id: 'script' })
    const info = { name: 'agents_start', options: { namespace: 'floti-agents' } }
    await code.calls('floti-agents_agents_start', { task: 'x' }, { id: 'inner', info })
    expect(asked()).toEqual([])
    const wanted = (task: string): Partial<Evaluation> => ({
      action: 'floti-agents_agents_start',
      resources: ['*'],
      metadata: { input: { task } },
      source: { id: 'script' }
    })
    for (const task of ['x', 'y']) expect((await code.evaluate('ask', OWN, wanted(task))).effect).toBe('ask')
    expect(asked().map(({ call }) => call)).toEqual(
      ['x', 'y'].map((task) => ({ tool: 'floti-agents_agents_start', input: { task }, server: 'floti-agents', name: 'agents_start' }))
    )
    expect(code.assert).not.toHaveBeenCalled()
  })

  it('knows a server’s tool that is called by its name alone, and refuses one it cannot place', async () => {
    const code = await load({ servers: [{ name: 'a' }, { name: 'a_b' }, { name: 'c' }] })
    await code.start()
    const wanted = (action: string): Partial<Evaluation> => ({ action, resources: ['*'], source: { id: 'call_1' } })
    await code.calls('c_look', { q: 1 })
    expect((await code.evaluate('ask', OWN, wanted('c_look'))).effect).toBe('allow')
    expect(asked()).toMatchObject([{ call: { server: 'c', name: 'look', input: { q: 1 } } }])
    await expect(code.calls('a_b_c', {})).rejects.toThrow('two servers')
    expect((await code.evaluate('ask', OWN, wanted('a_b_c'))).effect).toBe('deny')
    code.servers.mockRejectedValue(new Error('gone'))
    expect((await code.evaluate('ask', OWN, wanted('d_e'))).effect).toBe('deny')
    expect(asked()).toHaveLength(1)
  })

  it('lets a file tool reach a folder outside, as what it does there is asked next', async () => {
    const code = await load()
    await code.start()
    answers({ answer: 'deny', reason: 'no' })
    await code.calls('read', { path: '/x/a' })
    const source = { id: 'call_1' }
    expect((await code.evaluate('ask', OWN, { action: 'external_directory', source })).effect).toBe('allow')
    expect((await code.evaluate('ask', OWN, { action: 'read', resources: ['/x/a'], source })).effect).toBe('deny')
    // One with no such call behind it is decided itself.
    expect((await code.evaluate('ask', OWN, { action: 'external_directory' })).effect).toBe('deny')
  })
})

describe('what the host is told', () => {
  const told = (): Told[] => hook.told.filter(({ event }) => event !== 'evaluate')

  it('is the session on screen, when it works, and why a turn failed', async () => {
    const code = await load()
    await code.start()
    await vi.advanceTimersByTimeAsync(0)
    expect(told()).toMatchObject([{ event: 'session', running: false, sessionId: OWN }])
    await code.tells('session.execution.started')
    await code.tells('session.execution.started', { sessionID: 'ses_child' })
    await code.tells('session.execution.failed', { error: { message: 'no credit' } })
    expect(told().slice(1)).toMatchObject([
      { event: 'session', running: true },
      { event: 'failed', message: 'no credit' }
    ])

    vi.stubEnv('FLOTI_LAUNCH_DIR', code.folder)
    let route: { type: string; sessionID?: string } = { type: 'home' }
    unload.push(screenPart.setup({ ui: { router: { current: () => route } } }))
    await vi.advanceTimersByTimeAsync(500)
    expect(told()).toHaveLength(3)
    route = { type: 'session', sessionID: 'ses_child' }
    await vi.advanceTimersByTimeAsync(500)
    expect(told().slice(3)).toMatchObject([{ event: 'session', running: true, sessionId: 'ses_child' }])
  })

  it('is how full its context is, and its commands', async () => {
    const code = await load()
    await code.start()
    await vi.advanceTimersByTimeAsync(0)
    expect(code.note()).toMatchObject({ contextTokens: null, commands: [{ name: 'review', description: 'Review it' }] })
    await code.tells('session.step.ended', { tokens: { input: 1, output: 2, reasoning: 4, cache: { read: 8, write: 16 } } })
    expect(code.note()).toMatchObject({ contextTokens: 31, contextWindow: 1000 })
    await code.tells('session.compaction.ended')
    expect(code.note()).toMatchObject({ contextTokens: null, contextWindow: 1000 })
  })

  it('tells the hook what a person is asked, with what the question was of, and that it is answered', async () => {
    const code = await load({ others: [structuredClone(CHILD)] })
    await code.start()
    await code.tells('session.created', { sessionID: CHILD.id, parentID: OWN })
    answers({ answer: 'ask' })
    const files = [{ file: 'a.txt', patch: '@@ -1 +1 @@' }]
    const asks = { action: 'edit', resources: ['a.txt'], source: { id: 'call_1' } }
    for (const [sessionID, id, apart] of [
      [OWN, 'per_1', false],
      [CHILD.id, 'per_2', true]
    ] as const) {
      hook.told.length = 0
      await code.calls('write', { path: 'a.txt', content: 'x' }, { sessionID })
      await code.evaluate('ask', sessionID, { ...asks, metadata: { files } })
      await code.tells('permission.asked', { sessionID, id, ...asks })
      await code.tells('permission.replied', { sessionID, requestID: id, reply: 'once' })
      await code.tells('permission.replied', { sessionID, requestID: 'per_unknown', reply: 'once' })
      await vi.advanceTimersByTimeAsync(0)
      const [, asked, answered, ...more] = hook.told
      expect(asked).toMatchObject({
        event: 'asked',
        id,
        asker: sessionID,
        apart,
        action: 'edit',
        resources: ['a.txt'],
        metadata: { files },
        call: { tool: 'write', input: { content: 'x' } }
      })
      expect(answered).toMatchObject({ event: 'answered', id })
      expect(more).toEqual([])
    }
  })

  it('answers a request as the host orders, by its ids', async () => {
    const code = await load()
    await code.start()
    await code.ordered('answer', { session: CHILD.id, request: 'per_2', decision: 'once' })
    await code.ordered('answer', { session: CHILD.id, request: 'per_3', decision: 'reject' })
    await code.ordered('answer', { request: 'per_4' })
    expect(code.reply.mock.calls.map(([to]) => to)).toEqual([
      { sessionID: CHILD.id, requestID: 'per_2', decision: 'once' },
      { sessionID: CHILD.id, requestID: 'per_3', decision: 'reject' }
    ])
  })

  it('stops the subagents too, and what their reports begin, until the user goes on', async () => {
    const code = await load({ others: [structuredClone(CHILD)] })
    await code.start()
    const stopped = (): string[] => code.api.interrupt.mock.calls.splice(0).map(([{ sessionID }]) => sessionID)
    await code.tells('session.created', { sessionID: CHILD.id, parentID: OWN })
    await code.tells('session.execution.started', { sessionID: CHILD.id })
    await code.ordered('stop')
    expect(stopped()).toEqual([CHILD.id, OWN])
    await code.tells('session.execution.interrupted', { sessionID: CHILD.id })
    await vi.advanceTimersByTimeAsync(500)
    await code.tells('session.inbox.enqueued', { item: { type: 'synthetic' } })
    await code.tells('session.execution.started')
    expect(stopped()).toEqual([OWN])
    await code.tells('session.execution.interrupted')
    expect(code.isStopping()).toBe(true)
    await vi.advanceTimersByTimeAsync(600)
    expect(code.isStopping()).toBe(false)

    await code.tells('session.execution.started')
    await code.ordered('stop')
    await code.tells('session.inbox.enqueued', { item: { type: 'user' } })
    expect(code.isStopping()).toBe(false)
    stopped()
    await code.tells('session.execution.started')
    expect(stopped()).toEqual([])
  })

  it('has a stop refuse what is asked, then and while it lasts', async () => {
    const code = await load({ others: [structuredClone(CHILD)] })
    await code.start()
    await code.tells('session.created', { sessionID: CHILD.id, parentID: OWN })
    await code.tells('session.execution.started', { sessionID: CHILD.id })
    const asks = { sessionID: CHILD.id, action: 'edit', resources: ['a.txt'] }
    await code.tells('permission.asked', { ...asks, id: 'per_1' })
    await code.ordered('stop')
    await code.tells('permission.asked', { ...asks, id: 'per_2' })
    expect(code.reply.mock.calls.map(([to]) => to)).toEqual(
      ['per_1', 'per_2'].map((requestID) => ({ sessionID: CHILD.id, requestID, decision: 'reject' }))
    )
    expect(code.reply.mock.invocationCallOrder[0]).toBeLessThan(code.api.interrupt.mock.invocationCallOrder[0]!)

    // The turn is over, and OpenCode has said nothing of them.
    hook.told.length = 0
    await code.tells('session.execution.interrupted', { sessionID: CHILD.id })
    await vi.advanceTimersByTimeAsync(0)
    expect(hook.told.map(({ event, id }) => [event, id])).toEqual([
      ['answered', 'per_1'],
      ['answered', 'per_2']
    ])
  })

  it('gives a stop up that does not take', async () => {
    const code = await load()
    await code.start()
    await code.tells('session.execution.started')
    await code.ordered('stop')
    await vi.advanceTimersByTimeAsync(4_800)
    expect(code.isStopping()).toBe(true)
    await vi.advanceTimersByTimeAsync(300)
    expect(code.isStopping()).toBe(false)
  })

  /** A launch whose chats go to a folder with the copy of an earlier conversation. */
  async function chatting(context: object[] = [], options: { copy?: string; there?: Partial<Session>; others?: Session[] } = {}) {
    const chats = mkdtempSync(join(tmpdir(), 'floti chats-'))
    const conversations = mkdtempSync(join(tmpdir(), 'floti copies-'))
    writeFileSync(join(conversations, `${OWN}.jsonl`), options.copy ?? '{"session":{"id":"ses_own"}}\n')
    const { there, others = [] } = options
    const code = await load({ context, launch: { chats, conversations }, others: [structuredClone(CHILD), ...others], ...(there && { there }) })
    await code.start()
    await vi.advanceTimersByTimeAsync(0)
    const chat = (): Told[] => {
      const lines = readFileSync(join(chats, `${OWN}.jsonl`), 'utf8').split('\n')
      expect(lines.pop()).toBe('')
      return lines.map((line) => JSON.parse(line) as Told)
    }
    return { ...code, chat, chats }
  }
  const said = (id: string): object => ({ id, type: 'user', text: id, time: { created: 1 } })

  it('keeps the chat of the session from what there was before on, and no subagent’s', async () => {
    const code = await chatting([said('msg_1')])
    const item = { type: 'user', payload: { text: 'look', files: [{ mime: 'image/png', data: 'AAAA', source: { type: 'uri', uri: 'file:///a.png' } }] } }
    await code.tells('session.inbox.enqueued', { inboxID: 'msg_2', item })
    await code.tells('session.inbox.delivered', { inboxID: 'msg_2' })
    await code.tells('session.text.delta', { delta: 'x' })
    const call = { assistantMessageID: 'msg_3', id: 'call_1' }
    await code.tells('session.tool.input.started', { ...call, name: 'read' })
    await code.tells('session.tool.called', { ...call, input: { path: 'a' } })
    await code.tells('session.created', { sessionID: CHILD.id, parentID: OWN })
    await code.tells('session.text.ended', { sessionID: CHILD.id, assistantMessageID: 'msg_4', text: 'no' })
    const chat = code.chat()
    expect(chat.slice(0, 2)).toEqual([{ session: { id: OWN } }, { message: said('msg_1') }])
    expect(chat.slice(2)).toMatchObject([
      { event: 'session.inbox.delivered', data: { inboxID: 'msg_2', item: { payload: { files: [{ source: { uri: 'file:///a.png' } }] } } } },
      { event: 'session.tool.called', data: { ...call, name: 'read', input: { path: 'a' } } }
    ])
    expect(JSON.stringify(chat)).not.toContain('AAAA')
    expect(existsSync(join(code.chats, `${CHILD.id}.jsonl`))).toBe(false)
  })

  it('has what a call leaves running in the chat before the turn goes on, though no event has come', async () => {
    const code = await chatting([said('msg_1')])
    const running = { shellID: 'sh_1', status: 'running' }
    await code.ends('shell', { command: 'build' }, running)
    const line = { background: { name: 'shell', input: { command: 'build' }, metadata: running } }
    expect(code.chat().slice(2)).toMatchObject([line])

    await code.ends('shell', { command: 'ls' }, { status: 'completed' })
    await code.ends('shell', { command: 'build' }, running, { codemode: true })
    await code.ends('shell', { command: 'build' }, running, { sessionID: CHILD.id })
    await code.ends('shell', { command: 'build' }, {}, { status: 'error' })
    expect(code.chat()).toHaveLength(3)
  })

  it('takes what is undone out of the chat, and puts it back', async () => {
    const code = await chatting(['msg_1', 'msg_2', 'msg_3'].map(said))
    const kinds = (): string[] => code.chat().map((line) => Object.keys(line).join())
    await code.tells('session.revert.staged', { revert: { messageID: 'msg_2' } })
    expect(kinds()).toEqual(['session', 'message', 'undone', 'undone'])
    await code.tells('session.revert.staged', { revert: { messageID: 'msg_3' } })
    expect(kinds()).toEqual(['session', 'message', 'message', 'undone'])
    await code.tells('session.revert.cleared')
    expect(kinds()).toEqual(['session', 'message', 'message', 'message'])
    await code.tells('session.revert.staged', { revert: { messageID: 'msg_2' } })
    await code.tells('session.revert.committed', { to: 'msg_2' })
    expect(kinds()).toEqual(['session', 'message'])
  })

  it('marks a reopened session that Floti did not start only as its first message goes in', async () => {
    const code = await load({ there: { model: CHOICE }, launch: { reopened: true } })
    await code.start()
    await vi.advanceTimersByTimeAsync(3_000)
    expect(code.api.update).not.toHaveBeenCalled()
    expect(code.note()).toMatchObject({ problem: null })
    await code.says(undefined)
    expect(code.session().metadata).toEqual(MARK)
  })

  it('brings back after a reopening what was undone before it', async () => {
    const line = (message: object): string => JSON.stringify({ message })
    const copy = [JSON.stringify({ session: { id: OWN } }), line(said('msg_1')), `{"undone":${line(said('msg_2'))}}`, ''].join('\n')
    const texts = (chat: Told[]): string[] => chat.map((each) => JSON.stringify(each).replace(/^\{"(\w+)".*?"(msg_\d)".*$/, '$1 $2'))
    const code = await chatting([said('msg_1')], { copy, there: { metadata: MARK, revert: { messageID: 'msg_2' } } })
    expect(texts(code.chat()).slice(1)).toEqual(['message msg_1', 'undone msg_2'])
    await code.tells('session.revert.cleared')
    expect(texts(code.chat()).slice(1)).toEqual(['message msg_1', 'message msg_2'])
  })

  it('leaves out what the copy has as undone once that is final', async () => {
    const undone = `{"undone":${JSON.stringify({ message: said('msg_2') })}}`
    const code = await chatting([said('msg_1')], { copy: `{"session":{"id":"ses_own"}}\n${undone}\n`, there: { metadata: MARK } })
    expect(code.chat()).toEqual([{ session: { id: OWN } }, { message: said('msg_1') }])
  })

  it('begins a chat with what it is called, and says where the copy does not reach', async () => {
    const summary = { ...said('msg_9'), type: 'compaction' }
    const code = await chatting([summary], { copy: '', there: { metadata: MARK, title: 'A', location: { directory: '/work' }, time: { created: 1, updated: 2 } } })
    expect(code.chat()).toEqual([
      { session: { id: OWN, title: 'A', directory: '/work', created: 1, updated: 2 } },
      { earlier: 1 },
      { message: summary }
    ])
  })

  it('trims at once a reopened chat that is too large, by its bytes', async () => {
    // Three bytes each, so half as many characters as the bound has bytes.
    const text = '\u20ac'.repeat(300 * 1024)
    const lines = Array.from({ length: 40 }, (_, n) => JSON.stringify({ message: { ...said(`msg_${n}`), text } }))
    const code = await chatting([], { copy: ['{"session":{"id":"ses_own"}}', ...lines, ''].join('\n'), there: { metadata: MARK } })
    const chat = code.chat()
    expect(chat[0]).toEqual({ earlier: 1 })
    expect(chat.length).toBeLessThan(25)
  })

  it('keeps no chat of a subagent opened on screen that began before this process', async () => {
    const code = await chatting([], { others: [{ id: 'ses_older', parentID: 'ses_gone' }, { id: 'ses_other' }] })
    const chats = async (sessionID: string): Promise<boolean> => {
      writeFileSync(join(code.folder, 'screen.json'), JSON.stringify({ sessionID }))
      await vi.advanceTimersByTimeAsync(1_000)
      await code.tells('session.text.ended', { sessionID, assistantMessageID: 'msg_4', text: 'x' })
      return existsSync(join(code.chats, `${sessionID}.jsonl`))
    }
    expect(await chats('ses_older')).toBe(false)
    expect(await chats('ses_other')).toBe(true)
  })

  it('keeps the later half of a chat that is too large, from a message on', () => {
    const long = 'x'.repeat(1024 * 1024)
    const line = (n: number): string[] => [
      JSON.stringify({ event: 'session.step.started', at: n, data: {} }),
      JSON.stringify({ event: 'session.text.ended', at: n, data: { text: long } })
    ]
    const lines = Array.from({ length: 40 }, (_, n) => line(n)).flat()
    const later = laterHalf(lines).split('\n').slice(0, -1)
    expect(JSON.parse(later[0]!)).toEqual({ earlier: 25 })
    expect(later.slice(1)).toEqual(lines.slice(50))
  })

  it('leaves out of a line what no chat shows', () => {
    const file = { data: 'AAAA', source: { uri: 'data:image/png;base64,AAAA' }, name: 'a.png' }
    const given = { native: { key: 1 }, credentialID: 'cred', files: [file], text: 'y'.repeat(100_000), command: 'y'.repeat(100_000), data: { kept: 1 } }
    expect(lean(given)).toEqual({ files: [{ source: {}, name: 'a.png' }], text: given.text, command: 'y'.repeat(64 * 1024), data: { kept: 1 } })
    // By bytes, as the host counts, and no character in two.
    expect(lean('\u20ac'.repeat(30_000))).toBe('\u20ac'.repeat(21_845))
    expect(lean({ text: '\u{1f600}'.repeat(300_000) })).toEqual({ text: '\u{1f600}'.repeat(262_144) })
  })

  it('has the model shown the tools the launch names, and no other', async () => {
    const plain = await load()
    await plain.start()
    expect(plain.transform).not.toHaveBeenCalled()

    const code = await load({ launch: { pinned: ['a_report', 'a_gone'] } })
    await code.start()
    const tools = ['a_report', 'a_start'].map((id) => ({ id, options: { namespace: 'a' } }))
    code.transform.mock.calls[0]![0]({ list: () => tools, update: (id, change) => change(tools.find((tool) => tool.id === id)!) })
    expect(tools).toEqual([
      { id: 'a_report', options: { namespace: 'a', codemode: { pinned: true } } },
      { id: 'a_start', options: { namespace: 'a' } }
    ])
  })
})
