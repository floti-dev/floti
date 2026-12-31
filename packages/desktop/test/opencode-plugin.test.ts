import { existsSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import floti, {
  type Evaluation,
  type Model,
  type OpenCode,
  type Prompted,
  type Resolving,
  type Session
} from '../../../crates/host/src/agent/opencode/plugin/index'

/**
 * Floti's OpenCode plugin, with OpenCode's API faked: what it does with the
 * session, the model and the tools, and that nothing goes on when it cannot.
 */

const SOURCE = join(__dirname, '../../../crates/host/src/agent/opencode/plugin/index.ts')
const OWN = 'ses_own'
const CHOICE: Model = { providerID: 'standin', id: 'fast', variant: 'high' }
const ANOTHER: Model = { providerID: 'cloud', id: 'free' }
const MARK = { codemodeAgent: { childID: OWN, structured: false } }

interface Hooks {
  evaluate: (event: Evaluation) => Promise<void> | void
  prompt: (event: Prompted) => Promise<void> | void
  'experimental.model.resolve': (event: Resolving) => void
}

/** OpenCode with one session at most, which is there already when `there` is given. */
async function load(options: { there?: Partial<Session>; launch?: object | null; fails?: 'create' | 'update' } = {}) {
  const folder = mkdtempSync(join(tmpdir(), 'floti opencode-'))
  let session: Session | undefined = options.there && { id: OWN, ...options.there }
  const hooks = {} as Hooks
  const hook = (name: keyof Hooks, run: never): Promise<unknown> => {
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
  const ctx = {
    options:
      options.launch === undefined
        ? { folder, sessionID: OWN, model: { providerID: 'standin', id: 'fast' }, effort: 'high' }
        : options.launch && { folder, sessionID: OWN, ...options.launch },
    location: { directory: '/work' },
    permission: { hook },
    session: { hook, ...api }
  } as unknown as OpenCode
  const start = async (): Promise<void> => void unload.push(await floti.setup(ctx))
  return {
    api,
    folder,
    start,
    session: () => session!,
    evaluate: async (effect: Evaluation['effect'], sessionID = OWN) => {
      const event: Evaluation = { sessionID, action: 'shell', resources: ['ls'], effect }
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

beforeEach(() => vi.useFakeTimers())
afterEach(() => {
  for (const end of unload.splice(0)) end()
  Reflect.deleteProperty(globalThis, Symbol.for('floti.opencode'))
  vi.useRealTimers()
})

describe('the OpenCode plugin', () => {
  it('is TypeScript that erases, on Node’s own modules alone', () => {
    const source = readFileSync(SOURCE, 'utf8')
    expect(() => stripTypeScriptTypes(source)).not.toThrow()
    for (const [, from] of source.matchAll(/^import .* from '(.*)'$/gm)) expect(from).toMatch(/^node:/)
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
    expect(code.note()).toEqual({ version: 1, sessionId: OWN, problem: null })
    expect((await code.evaluate('allow')).effect).toBe('ask')
    expect((await code.evaluate('deny')).effect).toBe('deny')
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
    expect((await code.evaluate('ask', 'ses_other')).effect).toBe('ask')

    expect(await code.says(ANOTHER)).toEqual(CHOICE)
    expect(code.resolve(CHOICE)).toEqual(CHOICE)
    expect((await code.evaluate('ask')).effect).toBe('ask')
  })
})
