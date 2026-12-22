import { describe, expect, it } from 'vitest'
import type {
  ClientMessage,
  ClientMessageState,
  ConversationBlock
} from '../../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { settle } from '../../runtime/testkit'
import { type HostRuntime, RequestFailed } from '../../runtime/types'
import { Outbox, outboxOf, pending } from './outbox'
import { rowsOf } from './rows'

const listed = (id: number, text: string, state: ClientMessageState = 'queued', more: Partial<ClientMessage> = {}) =>
  ({ id, text, at: id * 100, state, waitsFor: state === 'queued' ? 'working' : null, ...more }) satisfies ClientMessage

function open() {
  const asked: { channel: string; payload: unknown; answer: (value: unknown) => void; fail: (error: Error) => void }[] = []
  let state = 'online'
  let last: string | null = 'b1'
  const host = {
    state: { get: () => ({ state }), subscribe: () => () => {} },
    request: (channel: string, payload: unknown) =>
      new Promise((answer, fail) => asked.push({ channel, payload, answer, fail })),
    subscribe: () => ({ unsubscribe: () => {} })
  } as unknown as HostRuntime
  const outbox = new Outbox(host, 7)
  const stop = outbox.follow(() => last)
  const send = (text: string) => {
    outbox.write(text)
    return outbox.send()
  }
  return {
    outbox,
    asked,
    host,
    stop,
    send,
    say: (block: string) => void (last = block),
    goAway: () => void (state = 'offline'),
    comeBack: () => void (state = 'online'),
    answer: async (value: unknown) => {
      asked.at(-1)?.answer(value)
      await settle()
    },
    fail: async (error: Error) => {
      asked.at(-1)?.fail(error)
      await settle()
    },
    items: () => outbox.view.get().items,
    shown: () => outbox.view.get().items.map(({ text, standing }) => [text, standing])
  }
}

const lost = () => new RequestFailed('offline', null, 'the connection ended')

describe('a text sent to a session', () => {
  it('shows at once, waits, and is sent, as one item throughout', async () => {
    const { outbox, asked, send, answer, items, shown } = open()
    outbox.snapshot([])
    expect(send('  go on \n')).toBe(true)
    expect(outbox.view.get().draft).toBe('')
    expect(shown()).toEqual([['go on', 'sending']])
    const [first] = items()
    expect(asked).toMatchObject([{ channel: 'session:enqueue', payload: { hostSessionId: 7, text: 'go on' } }])
    // The list can tell of it before the answer does.
    outbox.event([listed(3, 'go on')])
    expect(shown()).toEqual([['go on', 'queued']])
    await answer({ messageId: 3 })
    outbox.event([listed(3, 'go on', 'sent')])
    expect(shown()).toEqual([['go on', 'sent']])
    expect(items()[0]?.key).toBe(first?.key)
  })

  it('is asked for once, however often Send is pressed', () => {
    const { outbox, asked, send } = open()
    send('go on')
    expect(outbox.send()).toBe(false)
    expect(asked).toHaveLength(1)
  })

  it('stays in the box when it is blank or the host is away', () => {
    const { outbox, asked, send, goAway } = open()
    expect(send(' \n')).toBe(false)
    goAway()
    expect(send('go on')).toBe(false)
    expect(outbox.view.get().draft).toBe('go on')
    expect(asked).toEqual([])
  })

  it('is not sent again by itself when the connection ends before the answer', async () => {
    const { outbox, asked, send, fail, shown, items } = open()
    outbox.snapshot([])
    send('go on')
    await fail(lost())
    expect(shown()).toEqual([['go on', 'unknown']])
    outbox.snapshot([])
    expect(shown()).toEqual([['go on', 'unknown']])
    expect(asked).toHaveLength(1)
    outbox.sendAgain(items()[0]?.key ?? '')
    expect(asked).toHaveLength(2)
    expect(shown()).toEqual([['go on', 'sending']])
  })

  it('is found in the host’s list after a reconnect, waiting or typed in', async () => {
    const { outbox, send, fail, shown } = open()
    outbox.snapshot([listed(2, 'go on', 'sent')])
    send('go on')
    await fail(lost())
    // The one from before is another text that says the same.
    outbox.snapshot([listed(2, 'go on', 'sent')])
    expect(shown()).toEqual([['go on', 'unknown']])
    outbox.snapshot([listed(2, 'go on', 'sent'), listed(3, 'go on')])
    expect(shown()).toEqual([['go on', 'queued']])
    send('and then')
    await fail(lost())
    outbox.snapshot([listed(3, 'go on'), listed(4, 'and then', 'sent')])
    expect(shown()).toEqual([['go on', 'queued']])
  })

  it('is not taken for another when it was sent before the host gave its list', async () => {
    const { outbox, send, fail, shown } = open()
    send('go on')
    await fail(lost())
    outbox.snapshot([listed(2, 'go on', 'sent')])
    expect(shown()).toEqual([['go on', 'unknown']])
  })

  it('says why it was refused, and can be sent again or let go', async () => {
    const { outbox, send, fail, items } = open()
    send('go on')
    await fail(new RequestFailed('refused', 'failed', 'The session has ended.'))
    expect(items()).toMatchObject([{ standing: 'failed', reason: 'The session has ended.' }])
    outbox.dismiss(items()[0]?.key ?? '')
    expect(items()).toEqual([])
  })

  it('is not sent again to a host that is away', async () => {
    const { outbox, asked, send, fail, goAway, shown, items } = open()
    send('go on')
    await fail(lost())
    goAway()
    outbox.sendAgain(items()[0]?.key ?? '')
    expect(shown()).toEqual([['go on', 'unknown']])
    expect(asked).toHaveLength(1)
  })
})

describe('what waits for a session', () => {
  it('can be cancelled, and goes only when the host took it back', async () => {
    const { outbox, asked, answer, fail, items, shown } = open()
    outbox.snapshot([listed(3, 'go on')])
    const key = items()[0]?.key ?? ''
    outbox.cancel(key)
    outbox.cancel(key)
    expect(asked).toMatchObject([{ channel: 'session:cancelQueued', payload: { hostSessionId: 7, messageId: 3 } }])
    expect(items()[0]?.cancelling).toBe(true)
    await fail(lost())
    expect(items()).toMatchObject([{ standing: 'queued', cancelling: false }])
    outbox.cancel(key)
    await answer({ cancelled: false })
    expect(shown()).toEqual([['go on', 'queued']])
    outbox.cancel(key)
    await answer({ cancelled: true })
    expect(shown()).toEqual([])
  })

  it('is shown from any client, with what became of it, and nothing from before', () => {
    const { outbox, shown, items } = open()
    outbox.snapshot([listed(1, 'old', 'sent'), listed(2, 'lost', 'dropped'), listed(3, 'mine', 'queued', { waitsFor: 'personTyped' })])
    expect(shown()).toEqual([['mine', 'queued']])
    expect(items()[0]?.behindTyping).toBe(true)
    outbox.event([listed(3, 'mine', 'dropped'), listed(4, 'other', 'cancelled')])
    expect(shown()).toEqual([['mine', 'dropped']])
  })

  it('goes when the host no longer lists it', async () => {
    const { outbox, send, answer, shown } = open()
    outbox.snapshot([])
    send('go on')
    await answer({ messageId: 3 })
    outbox.event([listed(9, 'later')])
    expect(shown()).toEqual([['later', 'queued']])
  })
})

describe('a text that was typed in', () => {
  const said = (id: string, text: string, at: number): ConversationBlock => ({ id, at, kind: 'user', text })
  const answered = (id: string): ConversationBlock => ({ id, at: 1, kind: 'assistant', text: id })
  const sent = (text: string) => {
    const { outbox, items } = open()
    outbox.snapshot([listed(3, text)])
    outbox.event([listed(3, text, 'sent')])
    return items()
  }
  const texts = (items: ReturnType<typeof sent>, blocks: ConversationBlock[]) =>
    pending(items, rowsOf(blocks, [])).map(({ text }) => text)

  it('stays until the conversation has it', () => {
    const items = sent('go on')
    expect(texts(items, [said('b0', 'go on', 200), answered('b1')])).toEqual(['go on'])
    expect(texts(items, [answered('b1'), said('b2', 'go on\r\n', 300)])).toEqual([])
  })

  it('goes when the next one was typed in', () => {
    const { outbox, items } = open()
    outbox.snapshot([listed(3, '/model'), listed(4, '/compact')])
    outbox.event([listed(3, '/model', 'sent'), listed(4, '/compact', 'sent')])
    expect(texts(items(), [answered('b1')])).toEqual(['/compact'])
  })

  it('goes with the next block when it is not recorded as it was sent', () => {
    expect(texts(sent('/compact'), [answered('b1')])).toEqual(['/compact'])
    expect(texts(sent('/compact'), [answered('b1'), answered('b2')])).toEqual([])
  })
})

it('keeps what was typed for each session while the app runs', () => {
  const { host } = open()
  outboxOf(host, 1).write('half a')
  expect(outboxOf(host, 1).view.get().draft).toBe('half a')
  expect(outboxOf(host, 2).view.get().draft).toBe('')
})
