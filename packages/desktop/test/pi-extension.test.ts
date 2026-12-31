import { EventEmitter } from 'node:events'
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { PassThrough } from 'node:stream'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import floti, { keepMouse, type PiApi } from '../../../crates/host/src/agent/pi/extension/floti'

/**
 * Floti's Pi extension, with Pi's API and `floti hook pi` faked: what it asks
 * the hook, and what it does with each answer.
 */

const SOURCE = join(__dirname, '../../../crates/host/src/agent/pi/extension/floti.ts')

/** One run of the hook, which ends when the test says. */
class HookRun extends EventEmitter {
  stdin = new PassThrough()
  stdout = new PassThrough()
  kill = vi.fn()

  constructor(
    readonly program: string,
    readonly args: string[]
  ) {
    super()
  }

  sent(): Record<string, unknown> {
    return JSON.parse(String(this.stdin.read())) as Record<string, unknown>
  }

  async answers(out: string, code = 0): Promise<void> {
    if (out !== '') this.stdout.write(out)
    await new Promise(setImmediate)
    this.emit('close', code)
  }
}

const runs = vi.hoisted(() => [] as unknown[]) as HookRun[]
const starts = vi.hoisted(() => ({ throws: false }))
vi.mock('node:child_process', () => ({
  spawn: (program: string, args: string[]) => {
    if (starts.throws) throw new Error('no such program')
    const run = new HookRun(program, args)
    runs.push(run)
    return run
  }
}))

type Handler = Parameters<PiApi['on']>[1]
type Context = Parameters<Handler>[1]

function load(env: Record<string, string> = {}, registerMcpServer: PiApi['registerMcpServer'] = vi.fn()) {
  vi.stubEnv('FLOTI_PI_HOOK', '/a b/floti')
  for (const [name, value] of Object.entries(env)) vi.stubEnv(name, value)
  const handlers = new Map<string, Handler>()
  const getCommands = vi.fn<PiApi['getCommands']>(() => [])
  const getAllTools = vi.fn<PiApi['getAllTools']>(() => [{ name: 'read' }, { name: 'tool_search', reachesTools: () => 'all' }])
  const registerProvider = vi.fn<PiApi['registerProvider']>()
  const unregisterProvider = vi.fn<PiApi['unregisterProvider']>()
  floti({
    on: (event, handler) => void handlers.set(event, handler),
    registerMcpServer,
    registerProvider,
    unregisterProvider,
    getCommands,
    getAllTools
  })
  const confirm = vi.fn<Context['ui']['confirm']>(async () => true)
  const notify = vi.fn()
  const ctx: Context = {
    cwd: '/work',
    hasUI: true,
    sessionManager: { getSessionId: () => 'p-1', getSessionFile: () => '/sessions/p-1.jsonl' },
    ui: { confirm, notify }
  }
  const fire = (type: string, more: object = {}, context: Partial<Context> = {}): Promise<unknown> =>
    Promise.resolve(handlers.get(type)!({ type, ...more }, { ...ctx, ...context }))
  return { fire, confirm, notify, getCommands, getAllTools, registerProvider, unregisterProvider }
}

/** The hook's `n`th run, once it has started. */
const run = (n: number): Promise<HookRun> =>
  vi.waitFor(() => {
    const found = runs[n]
    if (!found) throw new Error(`the hook has not run ${n + 1} times`)
    return found
  })

/** Has the hook take what it is told of a dialog in its run `n`, and says what that was. */
const told = async (n: number): Promise<unknown[]> => {
  const hook = await run(n)
  const { event, toolName, input } = hook.sent()
  await hook.answers('')
  return [event, toolName, input]
}

const BASH = { toolName: 'bash', input: { command: 'make' } }

beforeEach(() => {
  runs.length = 0
  starts.throws = false
})

afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllEnvs()
  vi.unstubAllGlobals()
  Reflect.deleteProperty(globalThis, Symbol.for('floti.local-models'))
})

describe('the mouse on Windows', () => {
  const ASK = '\x1b[?1049h\x1b[?1000h\x1b[?1006h'

  function terminal(tty = true) {
    const log: string[] = []
    const stdout = {
      isTTY: tty,
      write(text: string, done?: () => void): boolean {
        log.push(`write ${text}`)
        done?.()
        return true
      }
    }
    const load = vi.fn(async () => () => void log.push('vt input on'))
    return { log, stdout, load, stdin: { isTTY: tty } }
  }

  it('turns VT input on ahead of every write that asks for the mouse, and no other', async () => {
    const { log, stdout, stdin, load } = terminal()
    await keepMouse('win32', stdin, stdout, load)
    // /reload runs the extension again.
    await keepMouse('win32', stdin, stdout, load)
    const done = vi.fn()
    stdout.write('text')
    stdout.write(ASK, done)
    stdout.write('\x1b[?1000l')
    stdout.write(ASK)
    expect(log).toEqual([
      'write text',
      'vt input on',
      `write ${ASK}`,
      'write \x1b[?1000l',
      'vt input on',
      `write ${ASK}`
    ])
    expect(done).toHaveBeenCalledOnce()
  })

  it.each([
    ['off Windows', 'linux', true],
    ['with no terminal', 'win32', false]
  ])('leaves the output alone %s', async (_name, platform, tty) => {
    const { stdout, stdin, load } = terminal(tty)
    const write = stdout.write
    await keepMouse(platform, stdin, stdout, load)
    expect(stdout.write).toBe(write)
    expect(load).not.toHaveBeenCalled()
  })

  it("leaves the output alone where Pi's helper cannot be had", async () => {
    const { stdout, stdin } = terminal()
    const write = stdout.write
    await keepMouse('win32', stdin, stdout, () => Promise.reject(new Error('no such module')))
    expect(stdout.write).toBe(write)
  })
})

describe('a tool call', () => {
  it('is put to floti hook pi with its input and the conversation it is in', async () => {
    const pi = load()
    const done = pi.fire('tool_call', BASH)
    const hook = await run(0)
    expect([hook.program, hook.args]).toEqual(['/a b/floti', ['hook', 'pi']])
    expect(hook.sent()).toEqual({
      event: 'tool_call',
      pid: process.pid,
      cwd: '/work',
      sessionId: 'p-1',
      sessionFile: '/sessions/p-1.jsonl',
      ...BASH
    })
    await hook.answers('{"answer":"allow"}\n')
    expect(await done).toBeUndefined()
  })

  it.each([
    ['allow', { answer: 'allow' }, undefined],
    ['no answer', { answer: 'none' }, undefined],
    ['a refusal', { answer: 'deny', reason: 'Floti refused it: why.' }, { block: true, reason: 'Floti refused it: why.' }]
  ])('does what %s says and asks nobody', async (_name, answer, result) => {
    const pi = load()
    const done = pi.fire('tool_call', BASH)
    await (await run(0)).answers(JSON.stringify(answer))
    expect(await done).toEqual(result)
    expect(pi.confirm).not.toHaveBeenCalled()
  })

  it("asks in Pi's own dialog, and runs only on a yes", async () => {
    const pi = load()
    const refused = { block: true, reason: 'It was not approved in Pi.' }
    const answers: [() => Promise<boolean>, unknown][] = [
      [async () => true, undefined],
      [async () => false, refused],
      [() => Promise.reject(new Error('the dialog went')), refused]
    ]
    for (const [n, [answer, result]] of answers.entries()) {
      pi.confirm.mockImplementationOnce(answer)
      const signal = new AbortController().signal
      const done = pi.fire('tool_call', BASH, { signal })
      await (await run(3 * n)).answers('{"answer":"ask"}')
      expect(await done).toEqual(result)
      // A client is shown the dialog while it is open.
      expect(await told(3 * n + 1)).toEqual(['ask_start', 'bash', BASH.input])
      expect(await told(3 * n + 2)).toEqual(['ask_end', 'bash', BASH.input])
      expect(pi.confirm).toHaveBeenLastCalledWith('Run this command?', 'make', { signal })
    }
  })

  it('that is asked about is refused where Pi has no dialog', async () => {
    const pi = load()
    const done = pi.fire('tool_call', BASH, { hasUI: false })
    await (await run(0)).answers('{"answer":"ask"}')
    expect(await done).toMatchObject({ block: true })
    expect(pi.confirm).not.toHaveBeenCalled()
  })

  it('is asked about one at a time', async () => {
    const pi = load()
    let first!: (yes: boolean) => void
    pi.confirm.mockImplementationOnce(() => new Promise((resolve) => (first = resolve)))
    const one = pi.fire('tool_call', BASH)
    await (await run(0)).answers('{"answer":"ask"}')
    const two = pi.fire('tool_call', { toolName: 'write', input: { path: 'a.txt' } })
    // The second call was put to the hook before the first one's dialog opened.
    await (await run(1)).answers('{"answer":"ask"}')
    expect(await told(2)).toEqual(['ask_start', 'bash', BASH.input])
    expect(pi.confirm).toHaveBeenCalledTimes(1)
    first(false)
    expect(await one).toMatchObject({ block: true })
    expect(await told(3)).toEqual(['ask_end', 'bash', BASH.input])
    expect((await told(4)).slice(0, 2)).toEqual(['ask_start', 'write'])
    expect(await two).toBeUndefined()
    expect(pi.confirm).toHaveBeenLastCalledWith('Allow write?', 'a.txt', {})
  })

  it.each([
    ['mcp__docs__run', { path: '.', command: 'rm -rf x' }],
    ['deploy', { path: '.', to: 'production' }]
  ])('shows all that %s was given, whatever path is in it', async (toolName, input) => {
    const pi = load()
    const done = pi.fire('tool_call', { toolName, input })
    await (await run(0)).answers('{"answer":"ask"}')
    await done
    expect(pi.confirm).toHaveBeenLastCalledWith(`Allow ${toolName}?`, JSON.stringify(input), {})
  })

  it('shows what cannot be seen in it, and how much is left out', async () => {
    const pi = load()
    const ask = async (n: number, command: string): Promise<string> => {
      const done = pi.fire('tool_call', { toolName: 'powershell', input: { command } })
      await (await run(3 * n)).answers('{"answer":"ask"}')
      await done
      await told(3 * n + 1)
      await told(3 * n + 2)
      return pi.confirm.mock.lastCall![1]
    }
    expect(await ask(0, 'a\n\tb \u202e\x1b[2Jc')).toBe('a\n\tb <U+202E><U+001B>[2Jc')
    expect(await ask(1, 'x'.repeat(4_005))).toBe(`${'x'.repeat(4_000)}\n(5 more characters)`)
  })
})

describe('a hook that gives no answer', () => {
  const failures: [string, (hook: HookRun) => unknown][] = [
    ['fails', (hook) => hook.answers('{"answer":"allow"}', 1)],
    ['is killed', (hook) => hook.emit('close', null)],
    ['prints nothing', (hook) => hook.answers('')],
    ['prints junk', (hook) => hook.answers('allow')],
    ['prints another answer', (hook) => hook.answers('{"answer":"yes"}')],
    ['prints without end', (hook) => hook.answers('x'.repeat(70_000))],
    ['cannot start', (hook) => hook.emit('error', new Error('ENOENT'))]
  ]

  it.each(failures)('and %s is a question, or a refusal in Don’t ask', async (_name, fail) => {
    const pi = load()
    pi.confirm.mockResolvedValueOnce(false)
    const asked = pi.fire('tool_call', BASH)
    await fail(await run(0))
    expect(await asked).toMatchObject({ block: true })
    expect(pi.confirm.mock.lastCall![1]).toMatch(/^make\n\nFloti could not check this/)

    const strict = load({ FLOTI_PI_DONT_ASK: '1' })
    const refused = strict.fire('tool_call', BASH)
    await fail(await run(1))
    expect(await refused).toMatchObject({ block: true, reason: expect.stringMatching(/^Floti refused it/) })
    expect(strict.confirm).not.toHaveBeenCalled()
  })

  it('and was never named, or throws as it starts, is a question', async () => {
    const unnamed = load({ FLOTI_PI_HOOK: '' })
    await unnamed.fire('tool_call', BASH)
    expect(unnamed.confirm).toHaveBeenCalledTimes(1)
    starts.throws = true
    const broken = load()
    await broken.fire('tool_call', BASH)
    expect(broken.confirm).toHaveBeenCalledTimes(1)
  })

  it('and passes its deadline is ended and is a question', async () => {
    vi.useFakeTimers()
    const pi = load()
    const done = pi.fire('tool_call', BASH)
    await vi.advanceTimersByTimeAsync(29_999)
    expect(pi.confirm).not.toHaveBeenCalled()
    await vi.advanceTimersByTimeAsync(1)
    await done
    expect(runs[0]!.kill).toHaveBeenCalled()
    expect(pi.confirm).toHaveBeenCalledTimes(1)
  })

  it('and ends with exit 2 is a refusal: it decided, and could not say what', async () => {
    const pi = load()
    const done = pi.fire('tool_call', BASH)
    await (await run(0)).answers('', 2)
    expect(await done).toMatchObject({ block: true })
    expect(pi.confirm).not.toHaveBeenCalled()
  })
})

describe('what the session is doing', () => {
  it('is reported one event after another, as Pi says it', async () => {
    const pi = load()
    void pi.fire('session_start')
    void pi.fire('agent_start')
    void pi.fire('ui_prompt_start', { kind: 'confirm' })
    void pi.fire('ui_prompt_end')
    void pi.fire('agent_settled')
    void pi.fire('ui_prompt_end')
    const shutdown = pi.fire('session_shutdown')
    const sent: unknown[] = []
    for (let n = 0; n < 7; n++) {
      const hook = await run(n)
      expect(runs).toHaveLength(n + 1)
      const { event, kind, running, sessionId } = hook.sent()
      expect(sessionId).toBe('p-1')
      sent.push([event, kind ?? running])
      await hook.answers('')
    }
    await shutdown
    expect(sent).toEqual([
      ['session_start', undefined],
      ['agent_start', undefined],
      ['ui_prompt_start', 'confirm'],
      ['ui_prompt_end', true],
      ['agent_settled', undefined],
      ['ui_prompt_end', false],
      ['session_shutdown', undefined]
    ])
  })
})

describe('what Pi says of its context and its commands', () => {
  const folder = (): string => mkdtempSync(join(tmpdir(), 'pi launch '))
  const kept = (launch: string): unknown => JSON.parse(readFileSync(join(launch, 'pi.json'), 'utf8'))

  it('is kept whole in the launch folder as a session starts and wherever it changes', async () => {
    const launch = folder()
    const pi = load({ FLOTI_LAUNCH_DIR: launch })
    const skill = { name: 'skill:tidy', description: 'Tidies', source: 'skill' }
    pi.getCommands.mockReturnValue([{ ...skill, sourceInfo: { path: '/x' } } as typeof skill])
    // No model yet.
    await pi.fire('session_start')
    const none = { version: 1, sessionId: 'p-1', contextTokens: null, contextWindow: null, commands: [skill] }
    expect(kept(launch)).toEqual(none)

    let tokens = 0
    for (const event of ['tool_call', 'turn_end', 'session_compact', 'session_tree', 'model_select', 'agent_settled']) {
      tokens += 10
      const usage = { tokens, contextWindow: 200 }
      void pi.fire(event, {}, { getContextUsage: () => usage })
      expect(kept(launch), event).toEqual({ ...none, contextTokens: tokens, contextWindow: 200 })
    }
    void pi.fire('session_compact', {}, { getContextUsage: () => ({ tokens: null, contextWindow: 200 }) })
    expect(kept(launch)).toEqual({ ...none, contextWindow: 200 })
    expect(readdirSync(launch)).toEqual(['pi.json'])
  })

  it('stops nothing where it cannot be kept', async () => {
    const pi = load({ FLOTI_LAUNCH_DIR: join(folder(), 'gone') })
    const done = pi.fire('tool_call', BASH)
    await (await run(0)).answers('{"answer":"allow"}')
    expect(await done).toBeUndefined()
  })
})

describe('the tool families', () => {
  const FAMILIES = JSON.stringify({
    'floti-agents': { url: 'http://127.0.0.1:9/agents', description: 'Start agents.', direct: ['agents_report'] },
    'floti-browser': { url: 'http://127.0.0.1:9/browser', description: 'Drive the browser.', direct: [] }
  })
  const headers = { Authorization: 'Bearer ${FLOTI_AGENT_TOKEN}' }

  it('are registered with Pi for its search, which reads the token itself', () => {
    const register = vi.fn<PiApi['registerMcpServer']>()
    load({ FLOTI_PI_FAMILIES: FAMILIES, FLOTI_AGENT_TOKEN: 'a-token' }, register)
    const deferred = { headers, exposure: 'deferred', timeout: 600 }
    expect(register.mock.calls).toEqual([
      [
        'floti-agents',
        {
          ...deferred,
          url: 'http://127.0.0.1:9/agents',
          description: 'Start agents.',
          toolExposure: { agents_report: 'direct' }
        }
      ],
      [
        'floti-browser',
        { ...deferred, url: 'http://127.0.0.1:9/browser', description: 'Drive the browser.', toolExposure: {} }
      ]
    ])
    expect(JSON.stringify(register.mock.calls)).not.toContain('a-token')
  })

  it('are given all at once to a Pi that cannot defer them', () => {
    const taken: unknown[] = []
    const pi = load({ FLOTI_PI_FAMILIES: FAMILIES }, (name, server) => {
      if (server.exposure !== 'direct') throw new Error('unknown exposure')
      taken.push([name, server])
    })
    expect(taken).toEqual([
      ['floti-agents', { url: 'http://127.0.0.1:9/agents', headers, exposure: 'direct', timeout: 600 }],
      ['floti-browser', { url: 'http://127.0.0.1:9/browser', headers, exposure: 'direct', timeout: 600 }]
    ])
    void pi.fire('session_start')
    expect(pi.notify).not.toHaveBeenCalled()
  })

  it.each([
    ['its search is off', []],
    ['another tool has the name of its search', [{ name: 'tool_search' }]]
  ])('are given all at once where %s', async (_name, tools) => {
    const register = vi.fn<PiApi['registerMcpServer']>()
    const pi = load({ FLOTI_PI_FAMILIES: FAMILIES }, register)
    pi.getAllTools.mockReturnValue([{ name: 'read' }, ...tools])
    register.mockClear()
    void pi.fire('session_start')
    expect(register.mock.calls).toEqual([
      ['floti-agents', { url: 'http://127.0.0.1:9/agents', headers, exposure: 'direct', timeout: 600 }],
      ['floti-browser', { url: 'http://127.0.0.1:9/browser', headers, exposure: 'direct', timeout: 600 }]
    ])
    expect(pi.notify).not.toHaveBeenCalled()
  })

  it('stay with its search where it is on', () => {
    const register = vi.fn<PiApi['registerMcpServer']>()
    const pi = load({ FLOTI_PI_FAMILIES: FAMILIES }, register)
    void pi.fire('session_start')
    expect(register).toHaveBeenCalledTimes(2)
  })

  it('that Pi does not take are named to the user, and the rest still work', async () => {
    const register = vi.fn<PiApi['registerMcpServer']>((name) => {
      if (name === 'floti-agents') throw new Error('taken')
    })
    const pi = load({ FLOTI_PI_FAMILIES: FAMILIES }, register)
    expect(register).toHaveBeenLastCalledWith('floti-browser', expect.objectContaining({ exposure: 'deferred' }))
    void pi.fire('session_start')
    expect(pi.notify).toHaveBeenCalledWith('Pi did not take these Floti tools: floti-agents', 'warning')
  })

  describe('on a local model', () => {
    const SCRIPTS = { name: 'codemode', reachesTools: () => [] }
    const SEARCH = { name: 'tool_search', reachesTools: () => 'all' }
    const told = { url: 'http://127.0.0.1:9/local/v1', model: null }
    const env = { FLOTI_PI_FAMILIES: FAMILIES, FLOTI_PI_LOCAL: JSON.stringify(told), FLOTI_LOCAL_KEY: 'a-key' }
    beforeEach(() => vi.stubGlobal('fetch', () => new Promise(() => undefined)))
    const on = (name: string): Partial<Context> => ({ model: { provider: name } })

    function given(tools = [SEARCH, SCRIPTS]) {
      const register = vi.fn<PiApi['registerMcpServer']>()
      const pi = load(env, register)
      pi.getAllTools.mockReturnValue(tools)
      register.mockClear()
      const taken = (): (string | undefined)[] => register.mock.calls.splice(0).map(([, server]) => server.exposure)
      return { ...pi, register, taken }
    }

    it('are reached from scripts, but for those shown from the start', () => {
      const pi = given()
      void pi.fire('session_start', {}, on('floti-local'))
      expect(pi.register.mock.calls[0]).toEqual([
        'floti-agents',
        expect.objectContaining({ exposure: 'codemode', toolExposure: { agents_report: 'direct' } })
      ])
      expect(pi.taken()).toEqual(['codemode', 'codemode'])
    })

    it('are given all at once where Pi has no scripts', () => {
      const pi = given([SEARCH])
      void pi.fire('session_start', {}, on('floti-local'))
      expect(pi.taken()).toEqual(['direct', 'direct'])
    })

    it('change with the model, once the turn it is changed in is over', () => {
      const pi = given()
      void pi.fire('session_start', {}, on('openai'))
      expect(pi.taken()).toEqual([])
      void pi.fire('model_select', {}, on('floti-local'))
      expect(pi.taken()).toEqual(['codemode', 'codemode'])
      void pi.fire('agent_start', {}, on('floti-local'))
      void pi.fire('model_select', {}, on('openai'))
      expect(pi.taken()).toEqual([])
      void pi.fire('agent_settled', {}, on('openai'))
      expect(pi.taken()).toEqual(['deferred', 'deferred'])
    })

    it("stay with Pi's search for a provider of the user's called local", () => {
      const pi = given()
      void pi.fire('session_start', {}, on('local'))
      expect(pi.taken()).toEqual([])
    })
  })

  it('are none where the launch has none', () => {
    const register = vi.fn<PiApi['registerMcpServer']>()
    load({ FLOTI_PI_FAMILIES: '{}' }, register)
    load({}, register)
    expect(register).not.toHaveBeenCalled()
  })
})

describe('trusting a project', () => {
  function project(files: Record<string, string>): string {
    const cwd = mkdtempSync(join(tmpdir(), 'pi project '))
    for (const [name, text] of Object.entries(files)) {
      mkdirSync(dirname(join(cwd, name)), { recursive: true })
      writeFileSync(join(cwd, name), text)
    }
    return cwd
  }

  it.each([
    ['skills alone', { '.agents/skills/a/SKILL.md': '' }, 'yes'],
    ['settings that run nothing', { '.pi/settings.json': '{"theme":"dark","packages":[]}' }, 'yes'],
    ['an extension', { '.pi/extensions/a.ts': '' }, 'undecided'],
    ['a package', { '.pi/settings.json': '{"packages":["npm:a"]}' }, 'undecided'],
    ['an extension named in its settings', { '.pi/settings.json': '{"extensions":["../a.ts"]}' }, 'undecided'],
    ['a shell of its own', { '.pi/settings.json': '{"shellPath":"./sh"}' }, 'undecided'],
    ['settings that do not read', { '.pi/settings.json': '{' }, 'undecided'],
    ['MCP servers', { '.pi/mcp.json': '{}' }, 'undecided']
  ])('with %s', async (_name, files, trusted) => {
    const cwd = project(files)
    // For this session only: nothing asks Pi to remember it.
    expect(await load().fire('project_trust', { cwd })).toEqual({ trusted })
    const unattended = load({ FLOTI_PI_UNATTENDED: '1' })
    expect(await unattended.fire('project_trust', { cwd })).toEqual({ trusted: 'yes' })
  })
})

it('runs as it is written: its types erase, and it imports only from Node', () => {
  const source = readFileSync(SOURCE, 'utf8')
  const run = stripTypeScriptTypes(source)
  const from = [...run.matchAll(/^import .* from '(.+)'/gm)].map((match) => match[1])
  expect(from.length).toBeGreaterThan(0)
  expect(from.filter((name) => !name!.startsWith('node:'))).toEqual([])
})

describe('the local models', () => {
  const URL = 'http://127.0.0.1:9/local/v1'
  const ONE = { id: 'one', name: 'One', context: 20_000, pictures: true, thinking: { switch: true, levels: true } }
  const TWO = { id: 'two', name: 'Two', context: 65_536, pictures: false, thinking: { switch: false, levels: true } }

  /** What the host is asked, each answered when the test says. */
  let asked: { path: string; key: unknown; answers(data: unknown[], version: string): void; fails(): void }[] = []

  beforeEach(() => {
    asked = []
    vi.stubGlobal('fetch', (url: string, { headers, signal }: { headers: Record<string, string>; signal: AbortSignal }) =>
      new Promise<Response>((resolve, reject) => {
        signal.addEventListener('abort', () => reject(new Error('aborted')))
        asked.push({
          path: url.slice(URL.length),
          key: headers.Authorization,
          answers: (data, version) => resolve(new Response(JSON.stringify({ data, version }))),
          fails: () => resolve(new Response('no', { status: 503 }))
        })
      })
    )
  })

  const start = (model: unknown): ReturnType<typeof load> =>
    load({ FLOTI_PI_LOCAL: JSON.stringify({ url: URL, model }), FLOTI_LOCAL_KEY: 'a-key' })
  const ask = (n: number): Promise<(typeof asked)[number]> =>
    vi.waitFor(() => {
      const found = asked[n]
      if (!found) throw new Error(`the host was not asked ${n + 1} times`)
      return found
    })
  /** The ids Pi was given at each registration since the last look. */
  const given = (pi: ReturnType<typeof load>): string[][] =>
    pi.registerProvider.mock.calls.splice(0).map(([, { models }]) => (models as { id: string }[]).map(({ id }) => id))

  it('are the one of the launch at first, and what Pi can set of its thinking', () => {
    const pi = start(ONE)
    expect(asked).toEqual([])
    const [[name, provider]] = pi.registerProvider.mock.calls as [[string, { models: Record<string, unknown>[] }]]
    expect(name).toBe('floti-local')
    expect(provider).toMatchObject({ baseUrl: URL, api: 'openai-completions', apiKey: 'a-key' })
    expect(provider.models).toEqual([
      expect.objectContaining({ id: 'one', name: 'One', contextWindow: 20_000, maxTokens: 10_000, input: ['text', 'image'], reasoning: true })
    ])
    expect(provider.models[0]).toMatchObject({
      thinkingLevelMap: { off: 'off', minimal: null, low: null, medium: 'medium', high: null, max: null },
      compat: { thinkingFormat: 'qwen-chat-template', supportsReasoningEffort: false }
    })
  })

  it('are turned off by a level where a server of the user’s takes that', () => {
    const levels = (thinking: object): unknown => {
      const pi = start({ ...ONE, thinking: { byEffort: true, ...thinking } })
      return (pi.registerProvider.mock.calls[0]![1].models as unknown[])[0]
    }
    expect(levels({ switch: true, levels: false })).toMatchObject({
      thinkingLevelMap: { off: 'none', low: null, medium: 'medium', high: null },
      compat: { supportsReasoningEffort: true }
    })
    const both = levels({ switch: true, levels: true })
    expect(both).toMatchObject({ thinkingLevelMap: { off: 'none', low: 'low', medium: 'medium', high: 'high' } })
    expect(both).not.toHaveProperty('compat.thinkingFormat')
  })

  it('are asked for once Pi runs, and follow every change once the turn is over', async () => {
    const pi = start(null)
    expect(pi.registerProvider).not.toHaveBeenCalled()
    void pi.fire('session_start')
    const first = await ask(0)
    expect(first).toMatchObject({ path: '/models', key: 'Bearer a-key' })
    first.answers([ONE, TWO], 'v1')
    const second = await ask(1)
    expect(second.path).toBe('/models/after/v1')
    const [, provider] = pi.registerProvider.mock.calls[0]!
    expect((provider.models as unknown[])[1]).toMatchObject({
      maxTokens: 16_384,
      input: ['text'],
      thinkingLevelMap: { off: null, minimal: null, low: 'low', medium: 'medium', high: 'high', xhigh: null },
      compat: { supportsReasoningEffort: true }
    })
    expect(given(pi)).toEqual([['one', 'two']])

    void pi.fire('agent_start')
    second.answers([TWO], 'v2')
    const third = await ask(2)
    expect(given(pi)).toEqual([])
    void pi.fire('agent_settled')
    expect(given(pi)).toEqual([['two']])
    // The same again is nothing new to Pi, and none is no provider.
    third.answers([TWO], 'v2')
    const fourth = await ask(3)
    expect(given(pi)).toEqual([])
    fourth.answers([], 'v3')
    await ask(4)
    expect(pi.unregisterProvider).toHaveBeenCalledExactlyOnceWith('floti-local')
  })

  it('keep the one of the launch where it is gone, so that Pi takes no other', async () => {
    const pi = start(ONE)
    void pi.fire('session_start')
    ;(await ask(0)).answers([TWO], 'v1')
    ;(await ask(1)).answers([], 'v2')
    await ask(2)
    expect(given(pi)).toEqual([['one'], ['two', 'one'], ['one']])
    expect(pi.unregisterProvider).not.toHaveBeenCalled()
  })

  it('are there at once where Pi loads its extensions again', async () => {
    const pi = start(null)
    void pi.fire('session_start')
    ;(await ask(0)).answers([ONE], 'v1')
    await ask(1)
    void pi.fire('session_shutdown')
    expect(given(start(null))).toEqual([['one']])
    // The one that was shut down asks no more.
    expect(asked).toHaveLength(2)
  })

  it('are asked for again a while after the host did not answer', async () => {
    vi.useFakeTimers()
    const pi = start(null)
    void pi.fire('session_start')
    asked[0]!.fails()
    await vi.advanceTimersByTimeAsync(29_000)
    expect(asked).toHaveLength(1)
    await vi.advanceTimersByTimeAsync(2_000)
    expect(asked[1]).toMatchObject({ path: '/models' })
  })
})
