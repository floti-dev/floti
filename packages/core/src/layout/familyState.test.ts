import { describe, expect, it } from 'vitest'
import type { FamilyMember } from './family'
import {
  PLAIN_FAMILY,
  closeChild,
  crumbChildren,
  endedHeaderText,
  familyChildren,
  familyEntries,
  isPlainFamily,
  isPutAway,
  pruneFamilyState,
  readFamilyState,
  readFamilyStates,
  reopenChild,
  seeChild,
  shrinkChild,
  showChild,
  uncloseChild,
  type FamilyState
} from './familyState'

const running = (id: number): FamilyMember => ({ id, status: 'running', parentId: 1 })
const ended = (id: number): FamilyMember => ({ id, status: 'exited', parentId: 1 })

/** The family drawn as text: cards first `C`, last screens `S`, running headers `h`, ended headers `e`, in order. */
function drawn(children: readonly FamilyMember[], state: FamilyState, capacity: number, commandCards = false): string {
  return familyEntries(children, state, capacity, commandCards)
    .map(({ child, shape }) => `${{ card: 'C', screen: 'S', header: 'h', ended: 'e' }[shape]}${String(child.id)}`)
    .join(' ')
}

const state = (patch: Partial<FamilyState> = {}): FamilyState => ({ ...PLAIN_FAMILY, ...patch })

describe('familyEntries', () => {
  it('shows the running children as cards while the pane has room for them, in the order they started', () => {
    expect(drawn([running(2), running(3), running(4)], PLAIN_FAMILY, 3)).toBe('C2 C3 C4')
  })

  it('shows as many as fit as cards and the rest as one-line headers after them', () => {
    expect(drawn([running(2), running(3), running(4), running(5)], PLAIN_FAMILY, 2)).toBe('C2 C3 h4 h5')
  })

  it('draws a shrunk child as a header whatever room there is, after the cards', () => {
    expect(drawn([running(2), running(3), running(4)], state({ shrunk: [2] }), 5)).toBe('C3 C4 h2')
  })

  it('draws an ended child as a header saying how it ended, and gives its card to the next child that wants one', () => {
    expect(drawn([running(2), ended(3), running(4), running(5)], PLAIN_FAMILY, 2)).toBe('C2 C4 e3 h5')
  })

  it('draws an ended child pressed open as its last screen, in a card’s place', () => {
    expect(drawn([running(2), ended(3), running(4)], state({ screens: [3] }), 2)).toBe('C2 S3 h4')
  })

  it('leaves a child the user closed out, an ended one or a running one', () => {
    const family = [running(2), ended(3), running(4)]
    expect(drawn(family, state({ closed: [3] }), 3)).toBe('C2 C4')
    expect(drawn(family, state({ closed: [2] }), 3)).toBe('C4 e3')
  })

  it('gives a closed running card’s place to the next child that wants one', () => {
    const family = [running(2), running(3), running(4)]
    expect(drawn(family, PLAIN_FAMILY, 2)).toBe('C2 C3 h4')
    expect(drawn(family, state({ closed: [2] }), 2)).toBe('C3 C4')
  })

  it('puts the children the state orders first, then the rest as listed, so a child that starts is last', () => {
    expect(drawn([running(2), running(3), running(4)], state({ order: [4, 2] }), 3)).toBe('C4 C2 C3')
    expect(drawn([running(2), running(3), running(5)], state({ order: [4, 2] }), 3)).toBe('C2 C3 C5')
  })

  it('draws every child as a header with no room for a card', () => {
    expect(drawn([running(2), running(3)], PLAIN_FAMILY, 0)).toBe('h2 h3')
  })

  it('holds the children a view still has: all but the ones closed out', () => {
    const family = [running(2), ended(3), ended(4), running(5)]
    expect(familyChildren(family, state({ closed: [4, 5] }), false).map((child) => child.id)).toEqual([2, 3])
  })

  it('keeps a closed child closed when it ends', () => {
    expect(drawn([running(2), ended(3)], state({ closed: [3] }), 3)).toBe('C2')
  })
})

describe('shrinkChild', () => {
  it('shrinks a shown card to a header, and a header again changes nothing', () => {
    const shrunk = shrinkChild(PLAIN_FAMILY, running(2))
    expect(shrunk.shrunk).toEqual([2])
    expect(shrinkChild(shrunk, running(2))).toBe(shrunk)
  })

  it('puts an ended child’s last screen back to its header', () => {
    const open = state({ screens: [3] })
    expect(shrinkChild(open, ended(3)).screens).toEqual([])
  })
})

describe('showChild', () => {
  const family = [running(2), running(3), running(4), running(5)]

  it('shows a header as a card in the place of the last card, which shrinks to a header in its place', () => {
    const shown = showChild(PLAIN_FAMILY, family, 2, 4, false)
    expect(drawn(family, shown, 2)).toBe('C2 C4 h3 h5')
    expect(shown.shrunk).toEqual([3])
  })

  it('takes a shrunk child’s place among the cards the same way', () => {
    const arranged = state({ shrunk: [2] })
    const shown = showChild(arranged, family, 2, 2, false)
    expect(drawn(family, shown, 2)).toBe('C3 C2 h4 h5')
    expect(shown.shrunk).toEqual([4])
  })

  it('just un-shrinks the child when a card place is free', () => {
    const arranged = state({ shrunk: [3] })
    const shown = showChild(arranged, family, 4, 3, false)
    expect(shown.shrunk).toEqual([])
    expect(drawn(family, shown, 4)).toBe('C2 C3 C4 C5')
  })

  it('changes nothing for a child that is already a card', () => {
    expect(showChild(PLAIN_FAMILY, family, 2, 3, false)).toBe(PLAIN_FAMILY)
  })

  it('puts the child first when the pane has not been measured, so the last card is what falls away once it is', () => {
    const shown = showChild(PLAIN_FAMILY, family, null, 5, false)
    expect(drawn(family, shown, 3)).toBe('C5 C2 C3 h4')
    expect(drawn(family, shown, 1)).toBe('C5 h2 h3 h4')
  })

  it('treats a pane with no cards the same as one not measured', () => {
    expect(showChild(PLAIN_FAMILY, family, 0, 5, false).order[0]).toBe(5)
  })

  it('shows an ended child’s header as its last screen, and gives the last card’s place to it', () => {
    const mixed = [running(2), running(3), ended(4)]
    const shown = showChild(PLAIN_FAMILY, mixed, 2, 4, false)
    expect(drawn(mixed, shown, 2)).toBe('C2 S4 h3')
  })

  it('puts a last screen back to its header when another child takes its place', () => {
    const mixed = [running(2), ended(3), running(4)]
    const open = state({ screens: [3] })
    const shown = showChild(open, mixed, 2, 4, false)
    expect(drawn(mixed, shown, 2)).toBe('C2 C4 e3')
    expect(shown.screens).toEqual([])
  })

  it('brings a closed ended child back as its last screen when its row is pressed', () => {
    const mixed = [running(2), ended(3)]
    const closed = state({ closed: [3] })
    const shown = showChild(closed, mixed, 3, 3, false)
    expect(shown.closed).toEqual([])
    expect(drawn(mixed, shown, 3)).toBe('C2 S3')
  })

  it('is no change for a child it has never heard of', () => {
    expect(showChild(PLAIN_FAMILY, family, 2, 99, false)).toBe(PLAIN_FAMILY)
  })

  it('keeps the number of cards at what the pane holds however the children swap', () => {
    let arranged = PLAIN_FAMILY
    for (const press of [4, 5, 3, 2, 5, 4]) {
      arranged = showChild(arranged, family, 2, press, false)
      const cards = familyEntries(family, arranged, 2, false).filter((entry) => entry.shape === 'card')
      expect(cards).toHaveLength(2)
      expect(cards.map((entry) => entry.child.id)).toContain(press)
    }
  })
})

describe('closeChild', () => {
  it('takes an ended child out of the family view, and its last screen with it', () => {
    const closed = closeChild(state({ screens: [3] }), 3)
    expect(closed).toMatchObject({ closed: [3], screens: [] })
    expect(closeChild(closed, 3)).toBe(closed)
  })

  it('takes a running child’s card out of the family view and keeps its place in the order', () => {
    const arranged = state({ order: [4, 2, 3] })
    const closed = closeChild(arranged, 2)
    expect(closed).toEqual({ ...arranged, closed: [2] })
    expect(drawn([running(2), running(3), running(4)], closed, 3)).toBe('C4 C3')
  })
})

describe('reopenChild', () => {
  const family = [running(2), running(3), running(4)]

  it('puts a closed running child back where it was, the last card falling to a header when the pane is full', () => {
    const before = drawn(family, PLAIN_FAMILY, 2)
    const closed = closeChild(PLAIN_FAMILY, 2)
    expect(drawn(family, closed, 2)).toBe('C3 C4')
    const back = reopenChild(closed, running(2))
    expect(drawn(family, back, 2)).toBe(before)
    expect(back).toEqual(PLAIN_FAMILY)
  })

  it('puts it back in its place in an order the user arranged', () => {
    const arranged = state({ order: [3, 2, 4] })
    expect(drawn(family, reopenChild(closeChild(arranged, 2), running(2)), 3)).toBe('C3 C2 C4')
  })

  it('is the very same state for a child that is not closed', () => {
    const arranged = state({ shrunk: [3] })
    expect(reopenChild(arranged, running(2))).toBe(arranged)
  })
})

describe('crumbChildren', () => {
  const family = [running(2), ended(3), running(4), ended(5)]
  const ids = (children: readonly FamilyMember[]): number[] => children.map((child) => child.id)

  it('holds only the running children closed out of a family view that is drawn', () => {
    expect(ids(crumbChildren(family, state({ closed: [4, 5] }), true, false))).toEqual([4])
    expect(ids(crumbChildren(family, PLAIN_FAMILY, true, false))).toEqual([])
  })

  it('holds every child but the ended ones closed when no family view is drawn, in the family’s order', () => {
    expect(ids(crumbChildren(family, state({ closed: [4, 5], order: [4] }), false, false))).toEqual([4, 2, 3])
  })
})

describe('a command', () => {
  const command = (id: number, extra: Partial<FamilyMember> = {}): FamilyMember => ({
    ...running(id),
    command: 'pnpm test',
    ...extra
  })
  const failed = (id: number): FamilyMember => command(id, { status: 'exited', exitCode: 1 })
  const family = [running(2), command(3), running(4)]
  const ids = (children: readonly FamilyMember[]): number[] => children.map((child) => child.id)

  it('is put away until it is opened, and takes no place from the agents beside it', () => {
    expect(isPutAway(command(3), PLAIN_FAMILY, false)).toBe(true)
    expect(isPutAway(running(2), PLAIN_FAMILY, false)).toBe(false)
    expect(drawn(family, PLAIN_FAMILY, 2)).toBe('C2 C4')
    expect(familyChildren([command(3)], PLAIN_FAMILY, false)).toEqual([])
    expect(ids(crumbChildren(family, PLAIN_FAMILY, true, false))).toEqual([3])
  })

  it('is a card as an agent is while this device shows commands beside their session', () => {
    expect(isPutAway(command(3), PLAIN_FAMILY, true)).toBe(false)
    expect(drawn(family, PLAIN_FAMILY, 3, true)).toBe('C2 C3 C4')
    expect(ids(crumbChildren(family, PLAIN_FAMILY, true, true))).toEqual([])
  })

  it('is a card once opened, and a chip again once that card is closed', () => {
    const opened = reopenChild(PLAIN_FAMILY, command(3))
    expect(opened).toEqual(state({ opened: [3] }))
    expect(drawn(family, opened, 3)).toBe('C2 C3 C4')
    const closed = closeChild(opened, 3)
    expect(isPutAway(command(3), closed, false)).toBe(true)
    expect(isPutAway(command(3), closed, true)).toBe(true)
    expect(drawn(family, reopenChild(closed, command(3)), 3)).toBe('C2 C3 C4')
  })

  it('goes where the setting has it when a close is only taken back', () => {
    const back = uncloseChild(closeChild(PLAIN_FAMILY, 3), 3)
    expect(back).toEqual(PLAIN_FAMILY)
    expect(isPutAway(command(3), back, false)).toBe(true)
  })

  it('is a chip after it failed, whether the view is drawn or not, until it has been seen', () => {
    for (const commandCards of [true, false]) {
      for (const isDrawn of [true, false]) {
        expect(ids(crumbChildren([failed(3)], PLAIN_FAMILY, isDrawn, commandCards))).toEqual([3])
        expect(ids(crumbChildren([failed(3)], closeChild(PLAIN_FAMILY, 3), isDrawn, commandCards))).toEqual([3])
        expect(ids(crumbChildren([failed(3)], seeChild(PLAIN_FAMILY, 3), isDrawn, commandCards))).toEqual([])
      }
    }
  })
})

describe('pruneFamilyState', () => {
  it('drops the children that are gone from every list', () => {
    const arranged = state({ order: [2, 3, 4], shrunk: [3], closed: [4], opened: [3, 5], seen: [3, 6], screens: [2] })
    expect(pruneFamilyState(arranged, (id) => id !== 3)).toEqual(
      state({ order: [2, 4], shrunk: [], closed: [4], opened: [5], seen: [6], screens: [2] })
    )
  })

  it('is the very same state when every child is still there, and null when nothing is left', () => {
    const arranged = state({ shrunk: [3] })
    expect(pruneFamilyState(arranged, () => true)).toBe(arranged)
    expect(pruneFamilyState(arranged, () => false)).toBeNull()
  })

  it('knows a plain family from an arranged one', () => {
    expect(isPlainFamily(PLAIN_FAMILY)).toBe(true)
    expect(isPlainFamily(state({ closed: [2] }))).toBe(false)
  })
})

describe('endedHeaderText', () => {
  const at = (hours: number, minutes: number): string => new Date(2026, 10, 5, hours, minutes).toISOString()

  it('says Stopped and the time of day for a child its parent, the user or the host ended', () => {
    expect(endedHeaderText({ status: 'exited', stopped: true, endedAt: at(14, 52) })).toBe('Stopped · 14:52')
  })

  it('says who stopped a child: its parent by name, Floti, or a person on any device', () => {
    const ended = { status: 'exited', stopped: true, parentName: 'lead', endedAt: at(14, 52) }
    expect(endedHeaderText({ ...ended, endedBy: 'parent' })).toBe('Stopped by lead · 14:52')
    expect(endedHeaderText({ ...ended, endedBy: 'floti' })).toBe('Stopped by Floti · 14:52')
    expect(endedHeaderText({ ...ended, endedBy: 'person' })).toBe('Stopped · 14:52')
    expect(endedHeaderText({ ...ended, endedBy: 'person' }, true)).toBe('Stopped by you · 14:52')
    // Its parent stopped it, whatever this window's Stop said.
    expect(endedHeaderText({ ...ended, endedBy: 'parent' }, true)).toBe('Stopped by lead · 14:52')
    // A command child stopped by its parent shows no number either.
    expect(endedHeaderText({ ...ended, endedBy: 'parent', command: 'pnpm test', exitCode: 1 })).toBe(
      'Stopped by lead · 14:52'
    )
    expect(endedHeaderText({ status: 'exited', endedBy: 'exited', command: 'make', exitCode: 2, endedAt: null })).toBe(
      'exited 2'
    )
  })

  it('says Stopped by you for a child the user stopped from this window, and only when the host stopped it', () => {
    expect(endedHeaderText({ status: 'exited', stopped: true, endedAt: at(14, 52) }, true)).toBe(
      'Stopped by you · 14:52'
    )
    expect(endedHeaderText({ status: 'exited', stopped: false, endedAt: at(14, 52) }, true)).toBe('Done · 14:52')
  })

  it('says Done and the time of day for a child whose agent exited by itself, a record that never said stopped included', () => {
    expect(endedHeaderText({ status: 'exited', stopped: false, endedAt: at(9, 5) })).toBe('Done · 09:05')
    expect(endedHeaderText({ status: 'exited', endedAt: at(9, 5) })).toBe('Done · 09:05')
  })

  it('says Lost for a child its host lost track of', () => {
    expect(endedHeaderText({ status: 'lost', endedAt: at(23, 0) })).toBe('Lost · 23:00')
  })

  it('says exited and the code for a command child that exited on its own, with the time of day', () => {
    const command = 'pnpm test'
    expect(endedHeaderText({ status: 'exited', command, exitCode: 0, endedAt: at(14, 52) })).toBe('exited 0 · 14:52')
    expect(endedHeaderText({ status: 'exited', command, exitCode: 1, endedAt: at(9, 5) })).toBe('exited 1 · 09:05')
    expect(endedHeaderText({ status: 'exited', command, exitCode: 3, stopped: false, endedAt: at(9, 5) })).toBe(
      'exited 3 · 09:05'
    )
  })

  it('S37: says a wrapped code (0xC0000005) as it is, never 2147483647', () => {
    expect(endedHeaderText({ status: 'exited', command: 'pnpm test', exitCode: -1073741819, endedAt: at(14, 52) })).toBe(
      'exited -1073741819 · 14:52'
    )
  })

  it('says Stopped, not a number, for a command child the host ended', () => {
    const command = 'pnpm test'
    // The system's number for a process it killed (a Windows termination code,
    // clamped by the host) is not the command's exit code.
    const killed = { status: 'exited', command, exitCode: 2147483647, stopped: true, endedAt: at(9, 5) }
    expect(endedHeaderText(killed)).toBe('Stopped · 09:05')
    expect(endedHeaderText(killed, true)).toBe('Stopped by you · 09:05')
    expect(endedHeaderText({ ...killed, exitCode: 137 })).toBe('Stopped · 09:05')
  })

  it('says exited and the code without a time when it never saw the command end', () => {
    expect(endedHeaderText({ status: 'exited', command: 'make', exitCode: 2, endedAt: null })).toBe('exited 2')
    expect(endedHeaderText({ status: 'exited', command: 'make', exitCode: 0, endedAt: 'not a time' })).toBe('exited 0')
  })

  it('tells a command child whose code was never observed as an agent would be', () => {
    expect(endedHeaderText({ status: 'exited', command: 'make', exitCode: null, endedAt: at(14, 52) })).toBe(
      'Done · 14:52'
    )
    expect(endedHeaderText({ status: 'exited', command: 'make', stopped: true, endedAt: at(14, 52) })).toBe(
      'Stopped · 14:52'
    )
    expect(endedHeaderText({ status: 'lost', command: 'make', endedAt: null })).toBe('Lost')
  })

  it('does not read an exit code as a command’s for an agent child', () => {
    expect(endedHeaderText({ status: 'exited', exitCode: 1, endedAt: at(14, 52) })).toBe('Done · 14:52')
    expect(endedHeaderText({ status: 'exited', command: null, exitCode: 0, endedAt: at(14, 52) })).toBe('Done · 14:52')
  })

  it('leaves the time off when it never saw one end rather than guessing', () => {
    expect(endedHeaderText({ status: 'exited', stopped: true, endedAt: null })).toBe('Stopped')
    expect(endedHeaderText({ status: 'exited', endedAt: 'not a time' })).toBe('Done')
  })
})

describe('readFamilyState', () => {
  it('reads back the running children closed out of the view as it wrote them', () => {
    const closed = closeChild(state({ order: [3, 2] }), 2)
    expect(readFamilyState(JSON.parse(JSON.stringify(closed)))).toEqual(closed)
  })
})

describe('readFamilyStates', () => {
  it('reads an arrangement written down, dropping duplicates in a list', () => {
    expect(readFamilyStates({ 'session:7': { order: [3, 3, 2], shrunk: [2] } })).toEqual({
      'session:7': { order: [3, 2], shrunk: [2], closed: [], opened: [], seen: [], screens: [] }
    })
  })

  it('drops the parent whose arrangement does not read and keeps the others', () => {
    expect(
      readFamilyStates({ 'session:7': { shrunk: ['x'] }, 'session:8': { shrunk: [4] }, 'session:9': 'no' })
    ).toEqual({ 'session:8': { order: [], shrunk: [4], closed: [], opened: [], seen: [], screens: [] } })
  })

  it('is nothing for what is not an object or holds no arrangement', () => {
    expect(readFamilyStates(null)).toBeNull()
    expect(readFamilyStates([])).toBeNull()
    expect(readFamilyStates({ 'session:7': {} })).toBeNull()
    expect(readFamilyState({ order: [0] })).toBeNull()
  })
})
