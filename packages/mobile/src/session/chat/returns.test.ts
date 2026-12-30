import { expect, it } from 'vitest'
import { Cell } from '../../runtime/store'
import { HOST, settle } from '../../runtime/testkit'
import type { HostRuntime } from '../../runtime/types'
import { outboxOf } from './outboxes'
import { Returns } from './returns'

function open() {
  const host = {
    host: new Cell(HOST),
    state: new Cell({ state: 'online' }),
    sessions: new Cell({ list: [{ id: 7 }, { id: 8 }], asOf: 1, current: true }),
    request: () => Promise.resolve({ cancelled: true })
  } as unknown as HostRuntime
  const outbox = outboxOf(host, 7)
  const cancel = async (id: number, text: string) => {
    outbox.event([{ id, text, at: id, state: 'queued', waitsFor: 'working' }])
    outbox.cancel(outbox.view.get().items[0]?.key ?? '')
    await settle()
  }
  return { host, outbox, cancel }
}

it('gives the box the keyboard once for each message that comes back, after its text', async () => {
  const { outbox, cancel } = open()
  const returns = new Returns(outbox)
  outbox.write('and this')
  expect(returns.caret(outbox, true)).toBeNull()
  await cancel(1, 'go on')
  expect(outbox.view.get().draft).toBe('go on\n\nand this')
  expect(returns.caret(outbox, true)).toBe(5)
  expect(returns.caret(outbox, true)).toBeNull()
  await cancel(2, 'first')
  expect(returns.caret(outbox, true)).toBe(5)
})

it('leaves the keyboard where the user went, then and once they are back', async () => {
  const { host, outbox, cancel } = open()
  const returns = new Returns(outbox)
  await cancel(1, 'go on')
  expect(returns.caret(outbox, false)).toBeNull()
  expect(returns.caret(outbox, true)).toBeNull()
  // What came back before the box was there, or in another session's, is not news.
  expect(new Returns(outbox).caret(outbox, true)).toBeNull()
  expect(new Returns(outboxOf(host, 8)).caret(outbox, true)).toBeNull()
})

it('leaves the cursor after words that were said, also when they came out of sight', () => {
  const { outbox } = open()
  const returns = new Returns(outbox)
  outbox.write('Load')
  outbox.say('them.')
  expect(returns.caret(outbox, false)).toBe(10)
  expect(returns.caret(outbox, true)).toBeNull()
})
