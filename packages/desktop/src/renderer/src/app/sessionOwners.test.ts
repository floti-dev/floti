import { renderHook } from '@testing-library/react'
import { expect, it } from 'vitest'
import { sessionRef, type KeptArtifact, type PanelRef, type SavedPane, type SavedPaneLayout, type SessionActivityState, type SessionRecord } from '@floti/core/types'
import { claimOf, useSessionOwners, type OwnersDeps } from './sessionOwners'

const record = (id: number, claudeSessionId: string | null): SessionRecord => ({ id, claudeSessionId }) as SessionRecord
const there = (sessions: SessionRecord[], listed = true) => ({ sessions, activity: new Map(), listed })

const ownersOf = (more: Partial<OwnersDeps> = {}) =>
  renderHook(() =>
    useSessionOwners({
      sessions: [record(1, 'c1'), record(2, null)],
      activity: new Map([[1, { claudeSessionId: 'c1-now' } as SessionActivityState]]),
      byHost: new Map([['build-box', there([record(1, 'c9')])]]),
      saved: null,
      artifacts: new Map(),
      artifactsAnswered: false,
      lost: null,
      read: true,
      ...more
    })
  ).result.current

it('names each session by the conversation it is in now, host by host, and finds it by that name', () => {
  const { ownerOf, sessionOf } = ownersOf()
  expect([1, 2, 3].map((id) => ownerOf(sessionRef(id)))).toEqual(['c1-now', 'row-2', 'row-3'])
  expect(ownerOf(sessionRef(1, 'build-box'))).toBe('c9')
  expect(sessionOf('build-box', 'c9')).toEqual(sessionRef(1, 'build-box'))
  expect(sessionOf('local', 'c9')).toBeNull()
  // Kept before it was in a conversation.
  expect(sessionOf('build-box', 'row-1')).toEqual(sessionRef(1, 'build-box'))
})

it('names a tab’s session while it may still be there: listed, lost to a crash, or on a host not reached yet', () => {
  const lost = { sessions: [{ id: 5, conversationId: 'c5' }] } as OwnersDeps['lost']
  const { earlier } = ownersOf({ lost, byHost: new Map([['build-box', there([], true)], ['far', there([], false)]]) })
  const names = [sessionRef(1), sessionRef(5), sessionRef(6), sessionRef(6, 'build-box'), sessionRef(6, 'far')].map((ref) => earlier!.ownerOf(ref))
  expect(names).toEqual(['c1-now', 'c5', null, null, 'row-6'])
  expect(ownersOf({ read: false }).earlier).toBeNull()
})

it('has tabs with an artifact wait for the artifacts, which say whose it is, and goes on without a list that cannot be had', () => {
  const saved = (pane: SavedPane): SavedPaneLayout => ({ root: { panes: [pane], activeId: null }, focused: 0 })
  const artifact = saved({ kind: 'content', shows: 'artifact', artifact: 'a' })
  expect(ownersOf({ saved: artifact }).earlier?.isWaiting).toBe(true)
  expect(ownersOf({ saved: artifact, artifactsAnswered: true }).earlier?.isWaiting).toBe(false)
  expect(ownersOf({ saved: saved({ kind: 'settings' }) }).earlier?.isWaiting).toBe(false)
})

it('says how much a panel is a session’s own: an artifact it made, in whichever row, and a file in its folder by how deep that is', () => {
  const session = { id: 7, cwd: 'C:\\Work\\app', thread: 't1' }
  const artifacts = [{ id: 'a', session: 7 }, { id: 'b', session: 3, thread: 't1' }, { id: 'c', session: 3, thread: 't2' }] as KeptArtifact[]
  const artifact = (id: string): PanelRef => ({ kind: 'artifact', artifact: id })
  expect(['a', 'b', 'c', 'd'].map((id) => claimOf(artifact(id), session, artifacts))).toEqual([1, 1, 0, 0])
  const file = (path: string): PanelRef => ({ kind: 'file', root: 'C:\\work', path })
  expect(claimOf(file('c:\\work\\app\\a.ts'), session, [])).toBe(11)
  expect(claimOf(file('c:\\work\\app two\\a.ts'), session, [])).toBe(0)
  expect(claimOf({ kind: 'artifacts' }, session, artifacts)).toBe(0)
})
