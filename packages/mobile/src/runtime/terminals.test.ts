import { describe, expect, it } from 'vitest'
import type { PlainTerminal } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { TerminalList } from './terminals'

const terminal = (id: number, more: Partial<PlainTerminal> = {}): PlainTerminal => ({
  id,
  folder: '/work/site',
  shell: '/bin/zsh',
  title: null,
  running: [],
  startedAtMs: id * 100,
  openedBy: null,
  ...more
})

function listing(...first: PlainTerminal[]) {
  const terminals = new TerminalList()
  terminals.told(first)
  return { terminals, rows: () => terminals.shown.get().list.map(({ id, exited }) => (exited ? `${id} exited` : `${id}`)) }
}

describe('a terminal whose shell exited', () => {
  it('is told of while the user has not seen it, and only where they opened it here', () => {
    const { terminals, rows } = listing(terminal(1), terminal(2), terminal(3))
    terminals.hold(terminal(1))()
    terminals.told([terminal(1, { title: 'vim' }), terminal(2), terminal(3)])
    terminals.told([terminal(3)])
    expect(rows()).toEqual(['3', '1 exited'])
    expect(terminals.shown.get().list[1]?.title).toBe('vim')
    // Looked at once more, and left.
    terminals.hold(terminal(1))()
    expect(rows()).toEqual(['3'])
  })

  it('goes with its page where that was open as it exited', () => {
    const { terminals, rows } = listing(terminal(1))
    const leave = terminals.hold(terminal(1))
    terminals.told([])
    expect(rows()).toEqual(['1 exited'])
    leave()
    expect(rows()).toEqual([])
  })

  it('is not another that has its number since', () => {
    const { terminals, rows } = listing(terminal(1))
    terminals.hold(terminal(1))()
    terminals.told([terminal(1, { startedAtMs: 999 })])
    expect(rows()).toEqual(['1', '1 exited'])
  })
})

it('one closed here goes at once and is not told of as exited, whatever list was on its way', () => {
  const { terminals, rows } = listing(terminal(1, { startedAtMs: null }), terminal(2))
  const leave = terminals.hold(terminal(1, { startedAtMs: null }))
  terminals.closed(terminal(1, { startedAtMs: null }))
  expect(rows()).toEqual(['2'])
  terminals.told([terminal(1, { startedAtMs: null }), terminal(2)])
  expect(rows()).toEqual(['2'])
  terminals.told([terminal(2)])
  leave()
  expect(rows()).toEqual(['2'])
  // Its number again, of one whose start is not known either.
  terminals.told([terminal(1, { startedAtMs: null }), terminal(2)])
  expect(rows()).toEqual(['1', '2'])
})
