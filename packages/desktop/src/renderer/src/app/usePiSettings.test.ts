import { act, renderHook, waitFor } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'
import type { HostConnection } from '../../../shared/host/client'
import { usePiSettings, type PiSettingsDeps } from './usePiSettings'

/** A host that answers `piSetup:*` from `answers`, and tells of a change when asked to. */
function host(answers: Record<string, unknown>) {
  const asked: [string, unknown][] = []
  let changed: () => void = () => undefined
  const connection = {
    request: (channel: string, payload: unknown) => {
      asked.push([channel, payload])
      const answer = answers[channel]
      return answer instanceof Error ? Promise.reject(answer) : Promise.resolve(answer)
    },
    subscribe: (_channel: string, handlers: { event: () => void }) => {
      changed = () => handlers.event()
      return { unsubscribe: vi.fn() }
    }
  } as unknown as HostConnection
  const deps: PiSettingsDeps = {
    connection: () => Promise.resolve(connection),
    models: () => Promise.resolve({ models: ['a/b'] }),
    openTerminal: vi.fn(),
    undoable: vi.fn()
  }
  return { asked, deps, answers, tellChanged: () => changed() }
}

const SETUP = { packages: ['npm:demo'] }

describe('usePiSettings', () => {
  it('reads Pi’s setup while the page is on screen, and again when the host says it changed', async () => {
    const pi = host({ 'piSetup:get': SETUP, 'piSetup:providers': [] })
    const { result } = renderHook(() => usePiSettings(pi.deps, 'local'))
    await waitFor(() => expect(result.current.models).toEqual({ models: ['a/b'] }))
    expect(result.current.setup).toBe(SETUP)
    const later = { packages: [] }
    pi.answers['piSetup:get'] = later
    act(() => pi.tellChanged())
    await waitFor(() => expect(result.current.setup).toBe(later))
  })

  it('asks for nothing while it is not on screen', () => {
    const pi = host({})
    renderHook(() => usePiSettings(pi.deps, null))
    expect(pi.asked).toEqual([])
  })

  it('shows the terminal a sign-in runs in, and offers to undo a package taken out', async () => {
    const terminal = { id: 4, startedAtMs: 9, folder: '/home/me' }
    const pi = host({ 'piSetup:get': SETUP, 'piSetup:providers': [], 'piSetup:run': { terminal, undo: null }, 'piSetup:undo': SETUP })
    const { result } = renderHook(() => usePiSettings(pi.deps, 'h1'))
    await waitFor(() => expect(result.current.providers).toEqual([]))
    act(() => result.current.onRun({ command: 'signIn', provider: 'openai' }))
    await waitFor(() => expect(pi.deps.openTerminal).toHaveBeenCalledWith('h1', terminal))
    expect(pi.deps.undoable).not.toHaveBeenCalled()

    pi.answers['piSetup:run'] = { terminal: null, undo: 7 }
    act(() => result.current.onRun({ command: 'remove', source: 'npm:demo' }))
    await waitFor(() => expect(pi.deps.undoable).toHaveBeenCalledWith('Removed npm:demo', expect.any(Function)))
    const undo = vi.mocked(pi.deps.undoable).mock.calls[0]![1]
    await act(async () => expect(await undo()).toBeNull())
    expect(pi.asked.at(-1)).toEqual(['piSetup:undo', { undo: 7 }])
  })

  it('says why a change was refused, and why a server could not be asked', async () => {
    const refused = new Error('Pi is changing its settings. Try again.')
    const pi = host({ 'piSetup:get': SETUP, 'piSetup:providers': [], 'piSetup:change': refused, 'piSetup:probe': new Error('No answer.') })
    const { result } = renderHook(() => usePiSettings(pi.deps, 'local'))
    await waitFor(() => expect(result.current.setup).toBe(SETUP))
    act(() => result.current.onChange({ favorites: [] }))
    await waitFor(() => expect(result.current.problem).toBe(refused.message))
    expect(result.current.running).toBeNull()
    expect(await result.current.onProbe({ id: null, baseUrl: 'x', api: '', key: null })).toBe('No answer.')
  })
})
