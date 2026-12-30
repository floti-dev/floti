import { afterEach, expect, it, vi } from 'vitest'
import { bridge } from './bridge.testkit'
import { drafts } from './drafts'

vi.mock('./bridge', () => import('./bridge.testkit'))

afterEach(() => bridge.reset())

it('tells main when the first text that is not saved comes and when the last has gone', () => {
  const draft = { content: 'a', baseHash: 'h' }
  drafts.set('one', null)
  drafts.set('one', draft)
  drafts.set('one', { ...draft, content: 'ab' })
  drafts.set('two', draft)
  drafts.set('one', null)
  expect(bridge.sent('window:unsaved')).toEqual([true])
  drafts.set('two', null)
  expect(bridge.sent('window:unsaved')).toEqual([true, false])
})
