import { expect, it } from 'vitest'
import type { HostRuntime, StreamListener, TerminalListener } from '../../runtime/types'
import { follow, giveSize, listen, takeSize } from './calls'

/** A host that says what it was asked. */
function asked() {
  const all: unknown[][] = []
  const note = (...args: unknown[]) => {
    all.push(args)
    return Promise.resolve(null)
  }
  const host = { request: note, openTerminal: note, openStream: note } as unknown as HostRuntime
  return { host, all }
}

const [core, page] = [{} as TerminalListener, {} as StreamListener]

it('follows and lays out a plain terminal by its own channels, whatever session has its number', () => {
  const { host, all } = asked()
  const plain = { kind: 'plain', id: 3 } as const
  void takeSize(host, plain, { cols: 50, rows: 40 })
  void giveSize(host, plain)
  follow(host, plain, core)
  listen(host, plain, true, page)
  expect(all).toEqual([
    ['pterm:takeSize', { id: 3, cols: 50, rows: 40 }],
    ['pterm:giveSize', { id: 3 }],
    [plain, 'pterm:data', { id: 3 }, core],
    ['pterm:data', { id: 3, watch: true }, page]
  ])
})
