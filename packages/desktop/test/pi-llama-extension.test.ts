import { readFileSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import { join } from 'node:path'
import { afterEach, describe, expect, it, vi } from 'vitest'
import llamaCpp, { type PiApi } from '../../../crates/host/src/agent/pi/extension/llama'

/** Floti's Pi extension that sets up llama.cpp, with Pi's API faked. */

const SOURCE = join(__dirname, '../../../crates/host/src/agent/pi/extension/llama.ts')
const COMMAND = '/login llama.cpp'

type Handler = Parameters<PiApi['on']>[1]
type Context = Parameters<Handler>[1]

/** Pi with llama.cpp set up or not `before`, and `entered` as what its editor does on Enter. */
function start({ before = false, hasUI = true, entered }: { before?: boolean; hasUI?: boolean; entered?: () => void | Promise<void> }) {
  const pi = { configured: before, submitted: [] as string[], editor: 'own' }
  const shutdown = vi.fn()
  const refresh = vi.fn<Context['modelRegistry']['refresh']>(() => Promise.reject(new Error('no answer')))
  const setEditorText = vi.fn()
  const ctx: Context = {
    hasUI,
    modelRegistry: { getProviderAuthStatus: () => ({ configured: pi.configured }), refresh },
    shutdown,
    ui: {
      setEditorComponent(factory) {
        pi.editor = factory ? 'other' : 'own'
        if (!factory || !entered) return
        factory().onSubmit = (text) => {
          pi.submitted.push(text)
          return entered()
        }
      },
      setEditorText
    }
  }
  let handler: Handler | undefined
  llamaCpp({ on: (_event, given) => void (handler = given) })
  const fire = (reason: string): void => handler!({ reason }, ctx)
  return { pi, fire, shutdown, refresh, setEditorText }
}

afterEach(() => {
  vi.restoreAllMocks()
})

describe('in the TUI', () => {
  it('enters the login by itself, and closes Pi once it is set up and its models were asked for', async () => {
    const run = start({ entered: () => void (run.pi.configured = true) })
    run.fire('startup')
    expect(run.pi.editor).toBe('own')
    await vi.waitFor(() => expect(run.shutdown).toHaveBeenCalledOnce())
    expect(run.pi.submitted).toEqual([COMMAND])
    expect(run.refresh).toHaveBeenCalledWith(expect.objectContaining({ providers: ['llama.cpp'] }))
  })

  it.each([
    ['it was not set up', false],
    ['it was set up before, which says nothing of this time', true]
  ])('leaves Pi open where %s', async (_name, before) => {
    let answered = (): void => undefined
    const run = start({ before, entered: () => new Promise((resolve) => (answered = resolve)) })
    run.fire('startup')
    await vi.waitFor(() => expect(run.pi.submitted).toEqual([COMMAND]))
    answered()
    await new Promise(setImmediate)
    expect(run.shutdown).not.toHaveBeenCalled()
  })

  it('leaves Enter to the person where Pi does not say what its editor does, or fails', async () => {
    const silent = start({})
    silent.fire('startup')
    expect(silent.setEditorText).toHaveBeenCalledWith(COMMAND)
    const failing = start({ entered: () => Promise.reject(new Error('no')) })
    failing.fire('startup')
    await vi.waitFor(() => expect(failing.setEditorText).toHaveBeenCalledWith(COMMAND))
  })

  it('enters nothing in a session begun later', () => {
    const run = start({ entered: () => undefined })
    run.fire('new')
    expect(run.pi.editor).toBe('own')
    expect(run.setEditorText).not.toHaveBeenCalled()
  })
})

it.each([true, false])('in print mode says whether it is set up: %s', (before) => {
  const written = vi.spyOn(process.stderr, 'write').mockReturnValue(true)
  const run = start({ before, hasUI: false, entered: () => undefined })
  run.fire('startup')
  const [line] = written.mock.calls[0]!
  written.mockRestore()
  expect(JSON.parse(String(line))).toEqual({ provider: 'llama.cpp', configured: before })
  expect(run.pi.submitted).toEqual([])
})

it('runs as it is written: its types erase, and it imports nothing', () => {
  expect(stripTypeScriptTypes(readFileSync(SOURCE, 'utf8'))).not.toMatch(/^import /m)
})
