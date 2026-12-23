import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { FakeConnection, reconnectingReach } from '../../../../../test/fake-connection'
import { HostRequestError, type HostConnection } from '../../../../shared/host/client'
import type * as P from '../../../../shared/host/protocol'
import { CODE_LOOK_MS, createPhones, PHONE_CODE_MS, type AddingPhone } from './phones'

const PIXEL: P.AddedPhone = {
  id: 'aaaa1111',
  name: 'Pixel',
  addedAt: '2026-12-01T09:00:00Z',
  lastSeenAt: '2026-12-02T09:00:00Z',
  connected: false
}
const IPHONE: P.AddedPhone = { ...PIXEL, id: 'bbbb2222', name: 'iPhone', addedAt: '2026-12-03T09:00:00Z' }
const OFF: P.RouteState = { address: null, joined: false, problem: null }
const ON: P.RouteState = { address: { key: 'k', secret: 's', relays: [] }, joined: true, problem: null }

/** A host that answers each `phones:code` with the next code: code-1, code-2 and so on. */
function hostWithCodes(first = 1): FakeConnection {
  let next = first
  return new FakeConnection().answer('phones:code', () => {
    const text = `code-${next++}`
    return { text, rows: ['10', '01'], expiresAt: '2026-12-03T09:10:00Z' }
  })
}

const flush = (): Promise<unknown> => vi.advanceTimersByTimeAsync(0)
const codes = (host: FakeConnection): number => host.payloads('phones:code').length
const ends = (host: FakeConnection): number => host.payloads('phones:codeEnd').length

function adding(connection: () => Promise<HostConnection>) {
  const heard: AddingPhone[] = []
  const log: string[] = []
  const store = createPhones({ log: (line) => log.push(line) })
  const add = store.add({ id: 'local', name: 'This PC', connection }, (state) => heard.push(state))
  return { add, log, heard, last: () => heard.at(-1) }
}

describe('adding a phone', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })
  afterEach(() => {
    vi.useRealTimers()
  })

  /** A host with one phone on its list, and a code on screen. */
  async function shown(route = ON) {
    const host = hostWithCodes()
    const dialog = adding(() => Promise.resolve(host.asConnection()))
    await flush()
    host.snapshot('phones:state', [PIXEL])
    host.snapshot('route:state', route)
    host.push('route:state', ON)
    await flush()
    return { host, ...dialog }
  }

  it('shows the code once the host is joined to its relay, and keeps saying it turned reaching it on', async () => {
    const host = hostWithCodes()
    const { last, log } = adding(() => Promise.resolve(host.asConnection()))
    await flush()
    host.snapshot('phones:state', [])
    host.snapshot('route:state', OFF)
    await flush()
    expect(last()).toEqual({ turnsOnReach: true, code: null, problem: null, added: null })
    host.push('route:state', ON)
    expect(last()).toEqual({ turnsOnReach: true, code: { text: 'code-1', rows: ['10', '01'] }, problem: null, added: null })
    // A relay lost for a moment takes the code from nobody's screen.
    host.push('route:state', { ...ON, joined: false })
    expect(last()?.code?.text).toBe('code-1')
    expect(log).toEqual([])
  })

  it('says nothing is turned on where it was on already', async () => {
    const { last } = await shown()
    expect(last()?.turnsOnReach).toBe(false)
  })

  it('asks for another code before the one shown stops working, also when the time passed in sleep', async () => {
    const { host, last } = await shown()
    await vi.advanceTimersByTimeAsync(PHONE_CODE_MS - 60_000)
    expect(codes(host)).toBe(1)
    await vi.advanceTimersByTimeAsync(60_000)
    expect(codes(host)).toBe(2)
    expect(last()?.code?.text).toBe('code-2')
    vi.setSystemTime(Date.now() + PHONE_CODE_MS)
    await vi.advanceTimersByTimeAsync(CODE_LOOK_MS)
    expect(last()?.code?.text).toBe('code-3')
  })

  it('names the phone that came, and ends', async () => {
    const { host, last, heard } = await shown()
    host.push('phones:state', [{ ...PIXEL, connected: true }])
    expect(last()?.added).toBeNull()
    host.push('phones:state', [PIXEL, IPHONE])
    expect(last()).toMatchObject({ code: null, added: 'iPhone' })
    expect(ends(host)).toBe(1)
    const told = heard.length
    host.push('route:state', OFF)
    await vi.advanceTimersByTimeAsync(PHONE_CODE_MS)
    expect(heard).toHaveLength(told)
    expect(codes(host)).toBe(1)
  })

  it('names a phone that was on the list and was added again', async () => {
    const { host, last } = await shown()
    host.push('phones:state', [{ ...PIXEL, addedAt: IPHONE.addedAt }])
    expect(last()?.added).toBe('Pixel')
  })

  it('ends the code when it is closed, also one still being made', async () => {
    const { host, add, heard } = await shown()
    const told = heard.length
    add.close()
    add.close()
    expect(ends(host)).toBe(1)
    expect(host.subscriptions.size).toBe(0)
    await vi.advanceTimersByTimeAsync(PHONE_CODE_MS)
    expect(codes(host)).toBe(1)
    expect(heard).toHaveLength(told)

    const early = hostWithCodes()
    const dialog = adding(() => Promise.resolve(early.asConnection()))
    await Promise.resolve()
    expect(codes(early)).toBe(1)
    dialog.add.close()
    await flush()
    expect(ends(early)).toBe(1)
    expect(dialog.heard).toEqual([])
  })

  it('asks nothing of a host it reached only after it was closed', async () => {
    const host = hostWithCodes()
    const { add } = adding(() => Promise.resolve(host.asConnection()))
    add.close()
    await flush()
    expect(host.sent).toEqual([])
  })

  it('asks on the next connection when the one it asked on ended, and still knows which phones were there', async () => {
    const first = hostWithCodes()
    const reach = reconnectingReach(first)
    const { last } = adding(() => reach.connection())
    await flush()
    first.snapshot('phones:state', [PIXEL])
    first.snapshot('route:state', ON)
    await flush()
    const second = hostWithCodes(7)
    await reach.reconnect(second)
    await flush()
    second.snapshot('route:state', ON)
    expect(last()?.code?.text).toBe('code-7')
    second.snapshot('phones:state', [PIXEL, IPHONE])
    expect(last()?.added).toBe('iPhone')
  })

  it('says why there is no code, logs none, and asks again on Try again', async () => {
    let refuse = true
    const host = new FakeConnection().answer('phones:code', () => {
      if (refuse) throw new HostRequestError('phones:code', 'failed', 'The disk is full.')
      return { text: 'code-1', rows: ['1'], expiresAt: '' }
    })
    const { add, last, log } = adding(() => Promise.resolve(host.asConnection()))
    await flush()
    host.snapshot('phones:state', [])
    host.snapshot('route:state', ON)
    await flush()
    expect(last()).toMatchObject({ code: null, problem: 'The disk is full.' })
    refuse = false
    add.retry()
    await flush()
    expect(last()).toMatchObject({ code: { text: 'code-1' }, problem: null })
    host.push('route:state', { ...ON, joined: false, problem: 'No socket.' })
    expect(last()?.problem).toBe('No socket.')
    expect(log.join()).not.toContain('code-1')
  })
})

describe('the phones a host lets in', () => {
  const ref = (host: FakeConnection) => ({ id: 'b', name: 'build-box', connection: () => Promise.resolve(host.asConnection()) })

  it('are heard whole and on every change, and are null from a host that does not know them', async () => {
    const host = new FakeConnection()
    const heard: unknown[] = []
    const stop = createPhones({ log: () => undefined }).watch(ref(host), (phones) => heard.push(phones))
    await vi.waitFor(() => expect(host.subscriptions.has('phones:state')).toBe(true))
    host.snapshot('phones:state', [PIXEL])
    host.push('phones:state', [])
    host.subscriptions
      .get('phones:state')
      ?.error?.(new HostRequestError('phones:state', 'unavailable', 'No such channel.'))
    expect(heard).toEqual([[PIXEL], [], null])
    stop()
    expect(host.subscriptions.size).toBe(0)
  })

  it('are removed by id, and a refusal is said as it is', async () => {
    const host = new FakeConnection().answer('phones:remove', ({ id }) => {
      if (id !== PIXEL.id) throw new HostRequestError('phones:remove', 'failed', 'This phone is not on the list any more.')
      return null
    })
    const phones = createPhones({ log: () => undefined })
    expect(await phones.remove(ref(host), PIXEL.id)).toEqual({ ok: true })
    expect(await phones.remove(ref(host), 'gone')).toEqual({
      ok: false,
      message: 'This phone is not on the list any more.'
    })
  })
})
