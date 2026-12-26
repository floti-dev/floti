import { describe, expect, it } from 'vitest'
import type { SessionRecord } from '@floti/core'
import { EMPTY_LAYOUT, LOCAL_HOST_KEY, openTab, PLAIN_BACKEND } from '@floti/core/types'
import { endedConversation, resumedInPlace } from './resumeEnded'

const ended = (more: Partial<SessionRecord> = {}): SessionRecord =>
  ({ id: 3, status: 'exited', exitCode: 3, claudeSessionId: 'c1', backend: 'claude-code', ...more }) as SessionRecord

describe('the conversation an ended session is resumed by', () => {
  it('is there however it ended, with the agent it was started as', () => {
    expect(endedConversation(ended())).toEqual({ id: 'c1', agent: undefined })
    expect(endedConversation(ended({ exitCode: 0, agent: 'reviewer' }))).toEqual({ id: 'c1', agent: 'reviewer' })
    expect(endedConversation(ended({ stopped: true, endedBy: 'person' }))).not.toBeNull()
  })

  it.each<[string, Partial<SessionRecord>]>([
    ['runs', { status: 'running' }],
    ['was lost with its host', { status: 'lost' }],
    ['has no conversation', { claudeSessionId: null }],
    ['is a command', { command: 'pnpm test' }],
    ['is a plain tab', { backend: PLAIN_BACKEND }]
  ])('is not there for one that %s', (_, more) => {
    expect(endedConversation(ended(more))).toBeNull()
  })
})

describe('a resumed session', () => {
  const opened = [1, 3, 5].reduce((layout, id) => openTab(layout, { kind: 'session', id }), EMPTY_LAYOUT)
  const tabs = (layout: typeof opened): unknown => layout.groups.map((group) => group.tabs)

  it('has the tab of the one it goes on from', () => {
    const placed = resumedInPlace(opened, 3, 9, LOCAL_HOST_KEY)
    expect(tabs(placed)).toEqual([[1, 9, 5].map((id) => ({ kind: 'session', id }))])
  })

  it('has a tab of its own where that was closed meanwhile', () => {
    const placed = resumedInPlace(opened, 4, 9, LOCAL_HOST_KEY)
    expect(tabs(placed)).toEqual([[1, 3, 5, 9].map((id) => ({ kind: 'session', id }))])
  })
})
