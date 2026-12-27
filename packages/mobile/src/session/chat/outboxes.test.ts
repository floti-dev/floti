import { expect, it } from 'vitest'
import { Cell } from '../../runtime/store'
import { HOST, settle } from '../../runtime/testkit'
import type { Host, HostRuntime } from '../../runtime/types'
import { outboxOf } from './outboxes'

function open() {
  const asked: { channel: string; fail: (error: Error) => void }[] = []
  const entry = new Cell<Host>(HOST)
  const host = {
    host: entry,
    state: new Cell({ state: 'online' }),
    sessions: new Cell({ list: [{ id: 7 }], asOf: 1, current: true }),
    request: (channel: string) => new Promise((_, fail) => asked.push({ channel, fail }))
  } as unknown as HostRuntime
  return { host, entry, asked }
}

it('keeps what was typed for each session while the app runs', () => {
  const { host } = open()
  outboxOf(host, 1).write('half a')
  expect(outboxOf(host, 1).view.get().draft).toBe('half a')
  expect(outboxOf(host, 2).view.get().draft).toBe('')
})

it('sends no message to another computer than it was written to', async () => {
  const { host, entry, asked } = open()
  let read = (_: Uint8Array) => {}
  const ready = new Promise<Uint8Array>((resolve) => (read = resolve))
  const outbox = outboxOf(host, 7)
  outbox.attach(['a'], (key) => ({ key, thumb: new Cell(null), ready, drop: () => {} }))
  outbox.send()
  entry.set({ ...HOST, address: { ...HOST.address, host: 'other.example' } })
  read(new Uint8Array(3))
  await settle()
  expect(asked).toEqual([])
  expect(outbox.view.get().trouble).toContain('address was changed')
})
