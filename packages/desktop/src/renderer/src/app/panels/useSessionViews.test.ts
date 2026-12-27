import { act, renderHook } from '@testing-library/react'
import { beforeEach, expect, it, vi } from 'vitest'
import { DEFAULT_SETTINGS, type AppSettings, type SessionRecord } from '@floti/core/types'

const { resumed } = vi.hoisted(() => ({ resumed: vi.fn() }))
vi.mock('../chat/useSessionChat', () => ({ sessionChats: { resumed } }))
const { useSessionViews } = await import('./useSessionViews')

const session = (id: number, more: Partial<SessionRecord> = {}): SessionRecord => ({ id, status: 'running', backend: 'codex', ...more }) as SessionRecord
const settings = (more: Partial<AppSettings> = {}): AppSettings => ({ ...DEFAULT_SETTINGS, ...more })
const open = (given: AppSettings) => {
  const write = vi.fn()
  return { write, ...renderHook((now: AppSettings) => useSessionViews(now, write), { initialProps: given }) }
}
beforeEach(() => void resumed.mockReset())

it('shows a session in the view chosen for it, or the one new sessions open in, and a command in its terminal', () => {
  const { result } = open(settings({ newSessionView: 'chat', sessionViews: { 'local/1': 'terminal' } }))
  expect(result.current.viewOf('local', session(1))).toBe('terminal')
  expect(result.current.viewOf('far', session(1))).toBe('chat')
  expect(result.current.viewOf('local', session(2, { parentId: 1 }))).toBe('chat')
  expect(result.current.viewOf('local', session(3, { parentId: 1, backend: 'shell', command: 'pnpm test' }))).toBe('terminal')
})

it('keeps both of two choices made before the first is written', () => {
  const { result, write } = open(settings())
  act(() => {
    result.current.show('local', 1, 'chat')
    result.current.show('local', 2, 'chat')
  })
  expect(write).toHaveBeenLastCalledWith({ sessionViews: { 'local/1': 'chat', 'local/2': 'chat' } })
})

it('gives a session that went on as another its view and its chat', () => {
  const { result, write } = open(settings({ sessionViews: { 'local/1': 'chat' } }))
  act(() => result.current.wentOn(new Map([[1, 11], [2, 12]]), 'local'))
  expect(resumed.mock.calls).toEqual([['local', 1, 11], ['local', 2, 12]])
  expect(write).toHaveBeenCalledExactlyOnceWith({ sessionViews: { 'local/1': 'chat', 'local/11': 'chat' } })
})
