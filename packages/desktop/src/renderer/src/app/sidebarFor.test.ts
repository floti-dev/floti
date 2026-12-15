import { describe, expect, it } from 'vitest'
import type { PaneRef } from '@floti/core/types'
import { sidebarFor, sidebarOnTabClick } from './sidebarFor'

describe('sidebarFor', () => {
  it('brings the list each tab was opened from, and nothing for a tab that holds its own', () => {
    const cases: ReadonlyArray<[PaneRef, ReturnType<typeof sidebarFor>]> = [
      [{ kind: 'session', id: 1 }, 'sessions'],
      [{ kind: 'terminal', id: 1, path: 'C:\\p' }, 'sessions'],
      [{ kind: 'project', path: 'C:\\p' }, 'sessions'],
      [{ kind: 'sessions' }, 'sessions'],
      [{ kind: 'restore' }, 'sessions'],
      [{ kind: 'file', root: 'C:\\p', path: 'C:\\p\\a.ts' }, 'files'],
      [{ kind: 'settings' }, 'settings'],
      [{ kind: 'agent', name: 'lead' }, 'agents'],
      [{ kind: 'agent-draft', id: 1, copyOf: null, host: 'buildbox' }, 'agents'],
      [{ kind: 'conversation', sessionId: 'c1', title: 'Rate limits', project: '/work' }, null],
      [{ kind: 'browser' }, null]
    ]
    for (const [ref, view] of cases) expect([ref.kind, sidebarFor(ref)]).toEqual([ref.kind, view])
  })
})

describe('sidebarOnTabClick', () => {
  const session: PaneRef = { kind: 'session', id: 1 }
  const file: PaneRef = { kind: 'file', root: 'C:\\p', path: 'C:\\p\\a.ts' }

  it('leaves a put-away sidebar put away, whatever tab is clicked', () => {
    for (const ref of [session, file, { kind: 'settings' } as PaneRef, { kind: 'browser' } as PaneRef]) {
      expect([ref.kind, sidebarOnTabClick(ref, true)]).toEqual([ref.kind, null])
    }
  })

  it('keeps an open sidebar open, pointed at the clicked tab\'s view', () => {
    expect(sidebarOnTabClick(session, false)).toBe('sessions')
    expect(sidebarOnTabClick(file, false)).toBe('files')
    expect(sidebarOnTabClick({ kind: 'browser' }, false)).toBeNull()
  })
})
