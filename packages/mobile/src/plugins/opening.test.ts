import { describe, expect, it } from 'vitest'
import { type Known, openAgain, openingOf } from './opening'

const kept = { contentHash: 'one', files: {} }
const known = (more: Partial<Known> = {}): Known => ({ current: true, contentHash: 'one', revision: 1, kept, failed: false, ...more })
const AWAY = { current: false }

describe("a page's opening", () => {
  it('waits for its host, or for what the phone keeps', () => {
    expect(openingOf(null, known({ ...AWAY, kept: undefined }))).toBeNull()
    expect(openingOf(null, known({ ...AWAY, kept: null }))).toBeNull()
    expect(openingOf(null, known(AWAY))).toEqual({ turn: 1, version: 'one', contentHash: null, away: true })
    expect(openingOf(null, known({ kept: undefined }))).toEqual({ turn: 1, version: 'one', contentHash: 'one', away: false })
  })

  it('stays when its host goes and comes back with the same files', () => {
    const live = openingOf(null, known())
    expect(openingOf(live, known(AWAY))).toBe(live)
    expect(openingOf(live, known({ failed: true }))).toBe(live)
    const offline = openingOf(null, known(AWAY))
    expect(openingOf(offline, known())).toEqual({ turn: 1, version: 'one', contentHash: 'one', away: false })
  })

  it('is again once its files changed, or its host is back for what it could not do', () => {
    const live = openingOf(null, known())
    expect(openingOf(live, known({ contentHash: 'two' }))).toMatchObject({ turn: 2, contentHash: 'two' })
    expect(openingOf(openingOf(null, known(AWAY)), known({ failed: true }))).toMatchObject({ turn: 2, away: false })
  })

  it('goes by the revision of a plugin with no hash', () => {
    const live = openingOf(null, known({ contentHash: undefined }))
    expect(openingOf(live, known({ contentHash: undefined }))).toBe(live)
    expect(openingOf(live, known({ contentHash: undefined, revision: 2 }))).toMatchObject({ turn: 2, contentHash: undefined })
  })

  it('is another when the user loads it again, there or away', () => {
    const live = openingOf(null, known())
    expect(openAgain(live, known())).toMatchObject({ turn: 2, away: false })
    expect(openAgain(live, known(AWAY))).toMatchObject({ turn: 2, away: true })
    expect(openAgain(live, known({ ...AWAY, kept: null }))).toEqual({ ...live, turn: 2 })
  })
})
