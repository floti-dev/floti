import { act, render, renderHook, screen } from '@testing-library/react'
import { beforeEach, expect, it, vi } from 'vitest'
import type { PanelModes } from '@floti/ui'
import { FakeConnection, reconnectingReach } from '../../../../../test/fake-connection'
import type * as P from '../../../../shared/host/protocol'
import { createChatsAdapter } from '../host/chats'
import { useFileChanges } from './useFileChanges'

const { hosts } = vi.hoisted(() => ({ hosts: new Map<string, unknown>() }))
vi.mock('../bridge', () => ({ hostChats: (host: string) => hosts.get(host) }))
const { changesModes, FileChangesPane } = await import('./FileChangesPane')

let connection: FakeConnection

beforeEach(async () => {
  connection = new FakeConnection()
  const reach = reconnectingReach(connection)
  hosts.set('local', createChatsAdapter(reach))
  await reach.connection()
})

const PATH = 'C:\\work\\a.ts'
const file = (at: number): P.ChangedFile => ({ path: PATH, name: 'a.ts', added: at, removed: 0, deleted: false, at })
const edit = (id: string, session: string): P.RecordedEdit => ({
  id,
  at: 1,
  session,
  edit: { path: PATH, change: 'changed', added: 1, removed: 0, hunks: [], truncated: false }
})

it('reads the file’s edits, and reads them again only when this file changes', async () => {
  let edits = [edit('1', 'lead')]
  connection.answer('session:fileEdits', () => ({ edits, lost: 0 }))
  render(<FileChangesPane host="local" session={7} path={PATH} />)
  expect(screen.getByRole('status').textContent).toBe('Reading…')
  act(() => connection.snapshot('session:changes', { files: [file(1)], whole: true }))
  expect(await screen.findByRole('heading', { name: /^lead/ })).toBeDefined()
  expect(connection.payloads('session:fileEdits')).toEqual([{ hostSessionId: 7, path: PATH, limit: 20 }])
  act(() => connection.push('session:changes', { files: [{ ...file(2), path: 'C:\\work\\b.ts' }], gone: [], whole: true }))
  edits = [edit('2', 'builder'), ...edits]
  act(() => connection.push('session:changes', { files: [file(3)], gone: [], whole: true }))
  expect(await screen.findByRole('heading', { name: /^builder/ })).toBeDefined()
  expect(connection.payloads('session:fileEdits')).toHaveLength(2)
})

it('switches between the changes and the ways to show the file, while there is a file', () => {
  const onShow = vi.fn()
  const plain = changesModes(true, true, undefined, onShow)
  expect(plain).toMatchObject({ options: [{ name: 'Changes' }, { name: 'File' }], chosen: 'changes' })
  plain?.onChoose('file')
  expect(onShow).toHaveBeenLastCalledWith(false)
  const own: PanelModes = { label: 'Show as', options: [{ id: 'preview', name: 'Preview' }, { id: 'source', name: 'Source' }], chosen: 'source', onChoose: vi.fn() }
  const note = changesModes(false, true, own, onShow)
  expect(note?.options.map(({ name }) => name)).toEqual(['Changes', 'Preview', 'Source'])
  expect(note?.chosen).toBe('source')
  note?.onChoose('preview')
  expect(own.onChoose).toHaveBeenCalledWith('preview')
  note?.onChoose('changes')
  expect(onShow).toHaveBeenLastCalledWith(true)
  expect(own.onChoose).toHaveBeenCalledTimes(1)
  expect(changesModes(true, false, own, onShow)).toBeUndefined()
  // One that went while it was looked at leads back.
  expect(changesModes(false, false, own, onShow)?.options[0]?.name).toBe('Changes')
})

it('keeps which files show their changes, until one is opened as a file', () => {
  const { result } = renderHook(() => useFileChanges())
  const ref = { kind: 'file', root: 'C:\\work', path: PATH } as const
  expect(result.current.of(ref)).toBeUndefined()
  act(() => result.current.open('local', PATH, { session: 7, path: PATH }))
  expect(result.current.of(ref)).toEqual({ session: 7, path: PATH, shown: true })
  expect(result.current.of({ ...ref, host: 'studio' })).toBeUndefined()
  act(() => result.current.show(ref, false))
  expect(result.current.of(ref)?.shown).toBe(false)
  act(() => result.current.forget('local', PATH))
  expect(result.current.of(ref)).toBeUndefined()
})
