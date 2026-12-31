import { type EventEmitter } from 'node:events'
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import floti, {
  namesCommand,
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
  evaluate: (event: Evaluation) => Promise<void> | void
  prompt: (event: Prompted) => Promise<void> | void
  'experimental.model.resolve': (event: Resolving) => void
}

/** OpenCode with one session at most, which is there already when `there` is given. */
async function load(options: { there?: Partial<Session>; launch?: object | null; fails?: 'create' | 'update' } = {}) {
  const folder = mkdtempSync(join(tmpdir(), 'floti opencode-'))
  let session: Session | undefined = options.there && { id: OWN, ...options.there }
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
    get: vi.fn<OpenCode['session']['get']>(async () => structuredClone(session!)),
    update: vi.fn<OpenCode['session']['update']>(async ({ metadata }) => {
      refused('update')
      session!.metadata = metadata
    }),
    switchModel: vi.fn<OpenCode['session']['switchModel']>(async ({ model }) => void (session!.model = model)),
    prompt: vi.fn<OpenCode['session']['prompt']>(async () => undefined),
    interrupt: vi.fn<OpenCode['session']['interrupt']>(async () => undefined)
  }
  const happened: Happened[] = []
  let wake: () => void = () => undefined
  const assert = vi.fn<OpenCode['permission']['assert']>(async () => undefined)
  const ctx = {
    options:
      options.launch === undefined
        ? { folder, sessionID: OWN, model: { providerID: 'standin', id: 'fast' }, effort: 'high' }
        : options.launch && { folder, sessionID: OWN, ...options.launch },
    location: { directory: '/work' },
    permission: { hook: register, assert },
    tool: { hook: register },
    mcp: { list: async () => ({ data: [{ name: 'my server' }] }) },
    command: { list: async () => ({ data: [{ name: 'review', description: 'Review it', template: 'x' }] }) },
    model: { list: async () => ({ data: [{ ...CHOICE, limit: { context: 1000 } }] }) },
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
    /** Has OpenCode tell of `type`, and waits until the plugin has dealt with it. */
    tells: async (type: string, data: object = {}) => {
      happened.push({ type, data: { sessionID: OWN, ...data } })
      wake()
      await vi.advanceTimersByTimeAsync(0)
    },
    calls: (tool: string, input: unknown, more: Partial<Calling> = {}) =>
      hooks['execute.before']({ tool, input, sessionID: OWN, agent: 'build', messageID: 'msg_1', id: 'call_1', ...more }),
    evaluate: async (effect: Evaluation['effect'], sessionID = OWN, more: Partial<Evaluation> = {}) => {
      const event: Evaluation = { sessionID, action: 'webfetch', resources: ['https://example.com'], effect, ...more }
      await hooks.evaluate(event)
      return event
    },
    /** A message, which the screen puts `model` on first. */
    says: async (model: Model | undefined, metadata?: Record<string, unknown>) => {
      if (model !== undefined) session!.model = model
      await hooks.prompt({ sessionID: OWN, ...(metadata && { metadata }) })
      return session!.model
    },
    resolve: (model: Model, kind: Resolving['kind'] = 'primary') => {
      const event: Resolving = { sessionID: OWN, kind, model }
      hooks['experimental.model.resolve'](event)
      return event.model
    },
    note: () => JSON.parse(readFileSync(join(folder, 'opencode.json'), 'utf8')) as Record<string, unknown>
  }
}

const unload: (() => void)[] = []
const FLOTIS = { floti: true }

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

  it('puts a message of Floti’s, and the first one typed after it, on the launch’s model and effort', async () => {
    const code = await load()
    await code.start()
    expect(await code.says(undefined, FLOTIS)).toEqual(CHOICE)
    expect(await code.says({ ...CHOICE, variant: 'low' })).toEqual(CHOICE)
    expect(await code.says({ ...CHOICE, variant: 'low' })).toEqual({ ...CHOICE, variant: 'low' })
    expect(await code.says(undefined, FLOTIS)).toEqual({ ...CHOICE, variant: 'low' })
  })

  it('leaves the model alone where Floti was told none', async () => {
    const code = await load({ launch: {} })
    await code.start()
    expect(await code.says(ANOTHER)).toEqual(ANOTHER)
    expect(code.resolve(ANOTHER)).toEqual(ANOTHER)
    expect(code.api.switchModel).not.toHaveBeenCalled()
  })

  it('gives a turn no message began the launch’s model, and leaves a title’s alone', async () => {
    const code = await load()
    await code.start()
    expect(code.resolve(ANOTHER, 'title')).toEqual(ANOTHER)
    expect(code.resolve(ANOTHER)).toEqual(CHOICE)
    await code.says(CHOICE)
    expect(code.resolve(ANOTHER)).toEqual(ANOTHER)
  })

  it('sends a reopened session’s first message once, after it is set up', async () => {
    const code = await load({ there: { metadata: MARK } })
    const file = join(code.folder, 'first-message.txt')
    writeFileSync(file, 'go on')
    await code.start()
    expect(code.api.prompt).not.toHaveBeenCalled()
    await vi.advanceTimersByTimeAsync(0)
    expect(code.api.prompt).toHaveBeenCalledExactlyOnceWith({ sessionID: OWN, text: 'go on', metadata: FLOTIS })
    expect(existsSync(file)).toBe(false)
  })

  it('says so when the first message was not sent', async () => {
    const code = await load({ there: { metadata: MARK } })
    writeFileSync(join(code.folder, 'first-message.txt'), 'go on')
    code.api.prompt.mockRejectedValue(new Error('gone'))
    await code.start()
    await vi.advanceTimersByTimeAsync(0)
    expect(code.note()['problem']).toBe('the first message was not sent (gone)')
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
    const input = { command: 'echo x > out.txt' }
    await code.calls('shell', input, { info: { description: 'Runs it. Commands run on Windows using pwsh. Quote paths.' } })
    const source = { id: 'call_1' }
    const outside = await code.evaluate('ask', OWN, { action: 'external_directory', resources: ['C:/x/*'], source })
    expect(outside.effect).toBe('allow')
    expect((await code.evaluate('ask', OWN, { action: 'shell', resources: ['echo x'], source })).effect).toBe('ask')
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

  it('asks for a command line OpenCode finds no command in, and only once', async () => {
    const code = await load()
    await code.start()
    answers({ answer: 'ask' })
    await code.calls('shell', { command: '> notes.txt' })
    expect(code.assert).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ action: 'shell', resources: ['> notes.txt'], source: { type: 'tool', messageID: 'msg_1', id: 'call_1' } })
    )
    const again = await code.evaluate('ask', OWN, { action: 'shell', source: { id: 'call_1' } })
    expect(again.effect).toBe('allow')

    code.assert.mockRejectedValueOnce(new Error('rejected'))
    await expect(code.calls('shell', { command: 'cd x' }, { id: 'call_2' })).rejects.toThrow('rejected')
    const refused = await code.evaluate('ask', OWN, { action: 'shell', source: { id: 'call_2' } })
    expect(refused.effect).toBe('ask')
  })

  it.each([
    ['ls', true],
    ['cd x && npm test', true],
    ['git status | head', true],
    ['cd x', false],
    ['> a', false],
    ['A=1', false],
    ['if > a', false],
    ['# nothing', false],
    ['', false]
  ])('tells whether %o has a command OpenCode asks for: %o', (line, has) => {
    expect(namesCommand(line)).toBe(has)
  })

  it('asks for a tool of another plugin, and leaves a server’s to OpenCode’s own question', async () => {
    const code = await load()
    await code.start()
    answers({ answer: 'ask' })
    await code.calls('deploy', { to: 'x' }, { info: { name: 'deploy', options: {} } })
    expect(code.assert).toHaveBeenCalledTimes(1)
    expect(asked()).toHaveLength(1)

    const info = { name: 'look_up', options: { namespace: 'my_server' } }
    await code.calls('my_server_look_up', { q: 'x' }, { id: 'call_2', info })
    expect(code.assert).toHaveBeenCalledTimes(1)
    await code.evaluate('ask', OWN, { action: 'my_server_look_up', resources: ['*'], source: { id: 'call_2' } })
    expect(asked()[1]).toMatchObject({ call: { server: 'my_server', name: 'look_up', input: { q: 'x' } } })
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
})
