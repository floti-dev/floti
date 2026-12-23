import { describe, expect, it } from 'vitest'
import { pagesOfEnded } from './ended'

const tabs = { name: 'Tabs' }
const page = (hostId: string, sessionId: number) => ({ name: 'Session', params: { hostId, sessionId } })
const menu = { name: 'SessionMenu', params: { hostId: 'a', sessionId: 1 } }

describe('a session ended from its menu', () => {
  it('takes its own page with it', () => {
    expect(pagesOfEnded([tabs, page('a', 1), menu], 'a', 1)).toBe(2)
  })

  it('leaves the list it was ended from', () => {
    expect(pagesOfEnded([tabs, menu], 'a', 1)).toBe(1)
  })

  it('leaves the page of another session, and of one with its number on another host', () => {
    expect(pagesOfEnded([tabs, page('a', 2), menu], 'a', 1)).toBe(1)
    expect(pagesOfEnded([tabs, page('b', 1), menu], 'a', 1)).toBe(1)
  })
})
