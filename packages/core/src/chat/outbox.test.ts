import { describe, expect, it, vi } from 'vitest'
import type {
  ClientMessage,
  ClientMessageState,
  ConversationBlock
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Cell } from './store'
import { settle } from './chat.testkit'
import { type ChatHost, RequestFailed } from './host'
import { Outbox, pending, troubleOf } from './outbox'
import { type Row, rowsOf } from './rows'

const listed = (id: number, text: string, state: ClientMessageState = 'queued', more: Partial<ClientMessage> = {}) =>
  ({ id, text, at: id * 100, state, waitsFor: state === 'queued' ? 'working' : null, ...more }) satisfies ClientMessage

function open() {
  const asked: { channel: string; payload: unknown; answer: (value: unknown) => void; fail: (error: Error) => void }[] = []
  let state = 'online'
  let blocks: readonly ConversationBlock[] = []
  const view = new Cell<{ rows: readonly Row[] }>({ rows: [] })
  const tell = (now: readonly ConversationBlock[]) => {
    blocks = now
    view.set({ rows: rowsOf(now, []) })
  }
  const say = (id: string) => tell([{ id, at: 1, kind: 'assistant', text: id }])
  say('b1')
  let computer = 'desk'
  const sessions = new Cell<ReturnType<ChatHost['sessions']['get']>>({ list: [{ id: 7 }], current: true })
  const host = {
    here: () => {
      const then = computer
      return () => computer === then
    },
    sessions,
    state: { get: () => ({ state }), subscribe: () => () => {} },
    request: (channel: string, payload: unknown) =>
      new Promise((answer, fail) => asked.push({ channel, payload, answer, fail })),
    subscribe: () => ({ unsubscribe: () => {} })
  } as unknown as ChatHost
  const outbox = new Outbox(host, 7)
  const stop = outbox.follow({ view, has: (test) => blocks.some(test) })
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
    end: () => sessions.set({ list: [], current: true }),
    move: () => void (computer = 'other'),
    say,
    tell,
    blocks: () => blocks,
    doing: (state: string | undefined) => sessions.set({ list: [{ id: 7, state }], current: true }),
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

describe('words said into the box', () => {
  it('go in at the cursor and wait there, sent by nobody', () => {
    const { outbox, asked } = open()
    outbox.write('Load now')
    outbox.say('them', { start: 4, end: 4 })
    expect(outbox.view.get()).toMatchObject({ draft: 'Load them now', back: { caret: 9 } })
    outbox.say('Then measure.')
    expect(outbox.view.get()).toMatchObject({ draft: 'Load them now Then measure.', back: { caret: 27 } })
    expect(asked).toEqual([])
  })

  it('stay when a key that was pressed before they came is told of after', () => {
    const { outbox } = open()
    outbox.write('Load')
    outbox.say('them all.')
    outbox.write('Load n')
    expect(outbox.view.get().draft).toBe('Load them all. n')
    // The next change is the user's own.
    outbox.write('Load')
    expect(outbox.view.get().draft).toBe('Load')
    outbox.say('them')
    outbox.write('Load them now')
    expect(outbox.view.get().draft).toBe('Load them now')
  })

  it('are changed by the user at once, as any other text', () => {
    for (const [before, words, changed] of [
      ['', 'Hello.', 'Hello'],
      ['', 'Hello.', 'Hello!'],
      ['Say', 'hello there.', 'Say hello there'],
      ['Say', 'hello there.', 'Say hello ']
    ] as const) {
      const { outbox } = open()
      outbox.write(before)
      outbox.say(words)
      outbox.write(changed)
      expect(outbox.view.get().draft).toBe(changed)
    }
    // One key pressed in the empty box as they came.
    const { outbox } = open()
    outbox.say('Hello.')
    outbox.write('H')
    expect(outbox.view.get().draft).toBe('Hello.H')
  })

  it('are swapped for the text as it was said, and back, until the box is changed or sent', () => {
    const { outbox } = open()
    outbox.write('Now ')
    outbox.say('load them.', undefined, 'um load them.')
    const improved = { draft: 'Now load them.', back: { caret: 14 }, improved: { shows: 'improved', marks: [{ start: 4, end: 8 }] } }
    expect(outbox.view.get()).toMatchObject(improved)
    outbox.swap()
    expect(outbox.view.get()).toMatchObject({ draft: 'Now um load them.', back: { caret: 17 }, improved: { shows: 'original', marks: [{ start: 4, end: 6 }] } })
    outbox.swap()
    expect(outbox.view.get()).toMatchObject(improved)
    // A phone tells of the text it was given.
    outbox.write('Now load them.')
    expect(outbox.view.get().improved).not.toBeNull()
    outbox.write('Now load them. ')
    outbox.write('Now load them.')
    outbox.swap()
    expect(outbox.view.get()).toMatchObject({ draft: 'Now load them.', improved: null })
    outbox.say('Then stop.', undefined, 'And stop.')
    outbox.send()
    expect(outbox.view.get()).toMatchObject({ draft: '', improved: null })
    outbox.say('Then stop.')
    expect(outbox.view.get().improved).toBeNull()
  })

  it('are shown as not sent once the session has ended', () => {
    const { outbox, end } = open()
    outbox.write('Load')
    end()
    outbox.say('them.')
    expect(outbox.view.get()).toMatchObject({ draft: '', items: [{ text: 'Load them.', standing: 'failed', reason: 'Not sent.' }] })
  })
})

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

  it('can be sent now where the host says so, once a press, and waits on when it could not be', async () => {
    const { outbox, asked, answer, fail, items, shown } = open()
    const now = { canSendNow: true }
    outbox.snapshot([listed(2, 'before'), listed(3, 'go on', 'queued', now)])
    expect(items().map(({ canSendNow }) => canSendNow)).toEqual([false, true])
    const [before = '', key = ''] = items().map((item) => item.key)
    outbox.sendNow(before)
    outbox.sendNow(key)
    outbox.sendNow(key)
    expect(asked).toMatchObject([{ channel: 'session:sendNow', payload: { hostSessionId: 7, messageId: 3 } }])
    expect(items()[1]?.canSendNow).toBe(false)
    await answer({ sent: false })
    expect(items()[1]).toMatchObject({ standing: 'queued', canSendNow: true })
    outbox.sendNow(key)
    await fail(lost())
    expect(items()[1]?.canSendNow).toBe(true)
    outbox.cancel(key)
    expect(items()[1]?.canSendNow).toBe(false)
    await answer({ cancelled: false })
    outbox.sendNow(key)
    outbox.event([listed(2, 'before'), listed(3, 'go on', 'sent')])
    await answer({ sent: true })
    expect(shown()).toEqual([
      ['before', 'queued'],
      ['go on', 'sent']
    ])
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

  describe('and was given during a turn', () => {
    /** One given now, and the conversation's rows as they are drawn: all of it, unless `drawn`. */
    const given = async (text = 'go on') => {
      const opened = open()
      const { outbox, items, answer, doing } = opened
      doing('working')
      outbox.snapshot([listed(3, text, 'queued', { canSendNow: true })])
      outbox.sendNow(items()[0]?.key ?? '')
      outbox.event([listed(3, text, 'sent')])
      await answer({ sent: true })
      return { ...opened, shows: (drawn = opened.blocks()) => texts(items(), [...drawn]) }
    }

    it('stays while the agent goes on, waits on a prompt, or the connection ends', async () => {
      const { outbox, tell, doing, shows } = await given()
      tell([answered('b1'), answered('b2')])
      expect(shows()).toEqual(['go on'])
      doing('waiting')
      expect(shows()).toEqual(['go on'])
      doing(undefined)
      outbox.snapshot([listed(3, 'go on', 'sent')])
      expect(shows()).toEqual(['go on'])
    })

    it('goes for good once the conversation has it, drawn or not', async () => {
      const { tell, doing, shows } = await given()
      tell([answered('b1'), said('b2', 'go on', 300), answered('b3')])
      expect(shows()).toEqual([])
      expect(shows([answered('b3')])).toEqual([])
      // As after /clear, in the next turn.
      doing('idle')
      doing('working')
      tell([])
      expect(shows()).toEqual([])
    })

    it('goes for good with its turn when it is not recorded as it was sent', async () => {
      for (const over of ['idle', 'pending', 'error', 'gone']) {
        const { doing, shows, end } = await given('/compact')
        if (over === 'gone') end()
        else doing(over)
        expect(shows()).toEqual([])
        doing('working')
        expect(shows()).toEqual([])
      }
    })

    it('goes with a turn that ended while nobody looked', async () => {
      const { doing, shows, stop, outbox } = await given('/compact')
      stop()
      doing('idle')
      doing('working')
      outbox.follow({ view: new Cell({ rows: [] }), has: () => false })
      outbox.snapshot([listed(3, '/compact', 'sent')])
      expect(shows()).toEqual([])
    })

    it('is as any other where its turn had ended by the time that was known', async () => {
      const { outbox, items, tell, answer, doing } = open()
      doing('working')
      outbox.snapshot([listed(3, 'go on', 'queued', { canSendNow: true })])
      outbox.sendNow(items()[0]?.key ?? '')
      doing('idle')
      outbox.event([listed(3, 'go on', 'sent')])
      await answer({ sent: true })
      expect(items()).toMatchObject([{ standing: 'sent', duringTurn: false }])
      tell([answered('b1'), answered('b2')])
      expect(texts(items(), [answered('b1'), answered('b2')])).toEqual([])
    })

    it('is known by any client from those ahead of it, and hides none that is typed in after it', () => {
      const { outbox, items, tell, doing } = open()
      doing('working')
      outbox.snapshot([listed(3, 'ahead'), listed(4, 'given')])
      outbox.event([listed(3, 'ahead'), listed(4, 'given', 'sent')])
      tell([answered('b1'), answered('b2')])
      expect(texts(items(), [answered('b1'), answered('b2')])).toEqual(['ahead', 'given'])
      doing('idle')
      outbox.event([listed(3, 'ahead', 'sent'), listed(4, 'given', 'sent')])
      expect(texts(items(), [answered('b1'), answered('b2')])).toEqual(['ahead'])
    })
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

describe('a reply that did not get there from a notification', () => {
  const restored = (writing = '') => {
    const opened = open()
    opened.outbox.write(writing)
    const used = vi.fn()
    opened.outbox.restore('go on', used)
    return { ...opened, used, draft: () => opened.outbox.view.get().draft }
  }

  it('is in the box below what is being written, once, until it is sent', () => {
    const { outbox, used, draft, asked } = restored('half a')
    expect(draft()).toBe('half a\n\ngo on')
    expect(outbox.view.get().trouble).toBe('Your reply was not sent.')
    outbox.restore('go on', vi.fn())
    expect(draft()).toBe('half a\n\ngo on')
    expect(used).not.toHaveBeenCalled()
    outbox.send()
    expect(used).toHaveBeenCalledTimes(1)
    expect(asked.at(-1)).toMatchObject({ payload: { text: 'half a\n\ngo on' } })
  })

  it('is the user’s own once they change it', () => {
    const { outbox, used } = restored()
    outbox.write('go on')
    expect(used).not.toHaveBeenCalled()
    outbox.write('go on, please')
    outbox.write('')
    expect(used).toHaveBeenCalledTimes(1)
  })

  it('comes with the one before it, in its place', () => {
    const { outbox, draft } = restored('half a')
    outbox.restore('go on\n\nand stop', vi.fn())
    expect(draft()).toBe('half a\n\ngo on\n\nand stop')
  })

  it('is shown as not sent where the session has ended', () => {
    const { outbox, items, end } = open()
    end()
    const used = vi.fn()
    outbox.restore('go on', used)
    expect(outbox.view.get().draft).toBe('')
    expect(items()).toMatchObject([{ text: 'go on', standing: 'failed', reason: 'Not sent.' }])
    expect(used).toHaveBeenCalledTimes(1)
  })
})

function picture(key: string, body: Uint8Array | null = new Uint8Array(10)) {
  return { key, thumb: new Cell(null), ready: Promise.resolve(body), drop: vi.fn() }
}
const attached = (outbox: Outbox, ...keys: string[]) => outbox.attach(keys, (key) => picture(key))
const keys = (outbox: Outbox) => outbox.view.get().pictures.map(({ key }) => key)

describe('a message with pictures', () => {
  it('shows at once, brings its pictures and is asked for after them, with or without text', async () => {
    const { outbox, asked, answer, shown, items } = open()
    outbox.snapshot([])
    attached(outbox, 'a', 'b')
    expect(outbox.send()).toBe(true)
    expect(keys(outbox)).toEqual([])
    expect(shown()).toEqual([['', 'uploading']])
    expect(items()[0]?.pictures.map(({ key }) => key)).toEqual(['a', 'b'])
    await settle()
    await answer({ receivedBytes: 10 })
    await answer({ receivedBytes: 10 })
    const [first, second, third] = asked
    const ids = [first, second].map((each) => (each?.payload as { uploadId: string }).uploadId)
    expect(new Set(ids).size).toBe(2)
    expect(third).toMatchObject({ channel: 'session:enqueue', payload: { hostSessionId: 7, text: '', pictures: ids } })
    outbox.event([listed(3, '', 'queued', { pictures: ids })])
    expect(shown()).toEqual([['', 'queued']])
    expect(items()[0]?.pictures).toHaveLength(2)
  })

  it('has ten at most, and says so', () => {
    const { outbox } = open()
    attached(outbox, ...Array.from({ length: 9 }, (_, index) => `${index}`))
    expect(outbox.room).toBe(1)
    attached(outbox, 'x', 'y')
    expect(keys(outbox)).toHaveLength(10)
    expect(outbox.view.get().trouble).toBe('A message can have 10 pictures at most.')
    outbox.detach('x')
    expect(outbox.view.get()).toMatchObject({ trouble: null })
    expect(outbox.room).toBe(1)
  })

  it('leaves out one that could not be read, and says so', async () => {
    const { outbox } = open()
    outbox.attach(['a', 'b'], (key) => picture(key, key === 'a' ? null : undefined))
    await settle()
    expect(keys(outbox)).toEqual(['b'])
    expect(outbox.view.get().trouble).toBe('A picture could not be read.')
  })

  it('goes back in the box, with its text and why, when a picture is refused', async () => {
    const { outbox, send, fail, items } = open()
    attached(outbox, 'a')
    send('look')
    await settle()
    await fail(new RequestFailed('refused', 'failed', 'The picture is too large.'))
    expect(items()).toEqual([])
    expect(outbox.view.get()).toMatchObject({ draft: 'look', trouble: 'The picture is too large.' })
    expect(keys(outbox)).toEqual(['a'])
  })

  it('stays where it is when another is being written meanwhile, and can be sent again', async () => {
    const { outbox, asked, send, fail, items } = open()
    attached(outbox, 'a')
    send('look')
    await settle()
    outbox.write('next')
    await fail(new RequestFailed('refused', 'failed', 'The picture is too large.'))
    expect(items()).toMatchObject([{ text: 'look', standing: 'failed', reason: 'The picture is too large.', again: true }])
    outbox.sendAgain(items()[0]?.key ?? '')
    await settle()
    expect(asked.at(-1)?.channel).toBe('session:picture')
    expect(outbox.view.get().draft).toBe('next')
  })

  it('is not overtaken by what is sent after it', async () => {
    const { outbox, asked, send, answer, shown } = open()
    attached(outbox, 'a')
    send('look')
    send('and this')
    expect(shown()).toEqual([['look', 'uploading'], ['and this', 'uploading']])
    await settle()
    await answer({ receivedBytes: 10 })
    await answer({ messageId: 1 })
    expect(asked.map(({ payload }) => (payload as { text?: string }).text)).toEqual([undefined, 'look', 'and this'])
  })

  it('is cancelled on its way, and nothing more of it is sent', async () => {
    const { outbox, asked, send, answer, items } = open()
    attached(outbox, 'a')
    send('look')
    await settle()
    outbox.cancel(items()[0]?.key ?? '')
    expect(items()).toEqual([])
    await answer({ receivedBytes: 10 })
    expect(asked).toHaveLength(1)
    expect(outbox.view.get()).toMatchObject({ draft: 'look', items: [] })
    expect(keys(outbox)).toEqual(['a'])
  })

  it('is known by its pictures when its answer was lost', async () => {
    const { outbox, asked, send, answer, fail, shown } = open()
    outbox.snapshot([])
    attached(outbox, 'a')
    send('look')
    await settle()
    await answer({ receivedBytes: 10 })
    await fail(lost())
    outbox.snapshot([listed(1, 'look', 'queued', { pictures: ['another'] })])
    expect(shown()).toContainEqual(['look', 'unknown'])
    const { pictures } = asked[1]?.payload as { pictures: string[] }
    outbox.snapshot([listed(2, 'look', 'queued', { pictures })])
    expect(shown()).toEqual([['look', 'queued']])
  })

  it('says what became of one that was dropped, and can be sent again', async () => {
    const { outbox, asked, send, answer, items } = open()
    outbox.snapshot([])
    attached(outbox, 'a')
    send('look')
    await settle()
    await answer({ receivedBytes: 10 })
    await answer({ messageId: 1 })
    const { pictures } = asked[1]?.payload as { pictures: string[] }
    outbox.event([listed(1, 'look', 'dropped', { pictures })])
    expect(items().map(troubleOf)).toEqual([{ says: 'Not sent. The session ended, or a picture was gone.', unsure: false }])
    outbox.event([listed(1, 'look', 'dropped', { pictures, unsure: true })])
    expect(items().map(troubleOf)).toEqual([{ says: 'It may not have been sent.', unsure: true }])
    outbox.sendAgain(items()[0]?.key ?? '')
    expect(items()).toMatchObject([{ text: 'look', standing: 'uploading' }])
  })

  it('is told from a text by its wording, which stays as it was', async () => {
    const { outbox, send, answer, items } = open()
    outbox.snapshot([])
    send('go on')
    await answer({ messageId: 1 })
    outbox.event([listed(1, 'go on', 'dropped')])
    expect(items()).toMatchObject([{ again: false }])
    expect(items().map(troubleOf)).toEqual([{ says: 'Not sent. The session ended.', unsure: false }])
  })

  it('goes once the chat has it, pictures and all', () => {
    const { outbox, items } = open()
    outbox.snapshot([])
    outbox.event([listed(1, '', 'queued', { pictures: ['p'] })])
    outbox.event([listed(1, '', 'sent', { pictures: ['p'] })])
    const said = (pictures: number) =>
      rowsOf([{ kind: 'user', id: 'b1', at: 200, text: '', pictures: Array(pictures).fill({ type: 'image/png' }) } as ConversationBlock], [])
    expect(pending(items(), said(0))).toHaveLength(1)
    expect(pending(items(), said(1))).toEqual([])
  })
})

describe('a message with pictures that did not get there', () => {
  const refusal = () => new RequestFailed('refused', 'failed', 'The session has ended.')
  const waiting = async () => {
    const opened = open()
    attached(opened.outbox, 'a')
    opened.send('look')
    await settle()
    return opened
  }

  it('stays in the chat with why when its session has ended', async () => {
    const { outbox, end, fail, items } = await waiting()
    end()
    await fail(refusal())
    expect(items()).toMatchObject([{ text: 'look', standing: 'failed', reason: 'The session has ended.', pictureCount: 1 }])
    expect(outbox.view.get()).toMatchObject({ draft: '', pictures: [], trouble: null })
  })

  it('goes from the box to the chat when the end is told of only after it came back', async () => {
    const { outbox, end, fail, items } = await waiting()
    await fail(refusal())
    expect(outbox.view.get().draft).toBe('look')
    end()
    expect(items()).toMatchObject([{ text: 'look', standing: 'failed', reason: 'The session has ended.', pictureCount: 1 }])
    expect(outbox.view.get()).toMatchObject({ draft: '', pictures: [], trouble: null })
  })

  it('is put in the chat once its page is opened, where the session ended meanwhile', async () => {
    const { outbox, stop, end, fail, items } = await waiting()
    stop()
    await fail(refusal())
    end()
    outbox.follow({ view: new Cell({ rows: [] }), has: () => false })
    expect(items()).toMatchObject([{ text: 'look', standing: 'failed' }])
  })

  it('leaves alone what was never sent when the session ends', () => {
    const { outbox, end, items } = open()
    outbox.write('half a')
    end()
    expect(items()).toEqual([])
    expect(outbox.view.get().draft).toBe('half a')
  })

  it('does not go to another computer, and nor does the text behind it', async () => {
    const { outbox, asked, send, move, answer, items } = await waiting()
    send('and this')
    move()
    await answer({ receivedBytes: 10 })
    expect(asked).toHaveLength(1)
    const why = 'Not sent: this computer’s address was changed.'
    expect(outbox.view.get()).toMatchObject({ draft: 'look', trouble: why })
    expect(items()).toMatchObject([{ text: 'and this', standing: 'failed', reason: why }])
  })

  it('is matched by its pictures even where the host’s list was not known as it went', async () => {
    const { outbox, asked, answer, fail, items } = await waiting()
    await answer({ receivedBytes: 10 })
    await fail(lost())
    const { pictures } = asked[1]?.payload as { pictures: string[] }
    outbox.snapshot([listed(1, 'look', 'queued', { pictures })])
    expect(items()).toMatchObject([{ text: 'look', standing: 'queued', again: false }])
  })

  it('comes back without any of the pictures that cannot be read', async () => {
    const { outbox } = open()
    outbox.attach(['a', 'b', 'c'], (key) => picture(key, key === 'b' ? undefined : null))
    outbox.send()
    await settle()
    expect(keys(outbox)).toEqual(['b'])
    expect(outbox.view.get().trouble).toBe('A picture could not be read.')
  })

  it('has nothing to send again when all it had was a picture that cannot be read', async () => {
    const { outbox, items } = open()
    let unread: (body: null) => void = () => {}
    outbox.attach(['a'], (key) => ({ ...picture(key), ready: new Promise((resolve) => (unread = resolve)) }))
    outbox.send()
    outbox.write('next')
    await settle()
    unread(null)
    await settle()
    expect(items()).toMatchObject([{ standing: 'failed', reason: 'A picture could not be read.', again: false }])
  })
})

describe('a message that is cancelled', () => {
  const box = (outbox: Outbox) => {
    const { draft, back } = outbox.view.get()
    return { draft, caret: back && back.caret }
  }
  /** One with a picture that the host has queued as message 1. */
  async function queued() {
    const opened = open()
    const { outbox, asked, answer } = opened
    const one = picture('a')
    outbox.snapshot([])
    outbox.attach(['a'], () => one)
    opened.send('look')
    await settle()
    await answer({ receivedBytes: 10 })
    await answer({ messageId: 1 })
    const { pictures } = asked[1]?.payload as { pictures: string[] }
    const list = (state: ClientMessageState) => outbox.event([listed(1, 'look', state, { pictures })])
    list('queued')
    return { ...opened, one, list, cancel: () => outbox.cancel(opened.items()[0]?.key ?? '') }
  }

  it.each(['the list', 'the answer'])('comes back over what is in the box, where %s tells of it first', async (first) => {
    const { outbox, cancel, list, answer, one, items } = await queued()
    outbox.write('and then ')
    attached(outbox, 'b')
    cancel()
    if (first === 'the list') list('cancelled')
    expect(box(outbox)).toEqual({ draft: 'and then ', caret: null })
    await answer({ cancelled: true })
    list('cancelled')
    expect(box(outbox)).toEqual({ draft: 'look\n\nand then ', caret: 4 })
    expect(keys(outbox)).toEqual(['a', 'b'])
    expect(one.drop).not.toHaveBeenCalled()
    expect(items()).toEqual([])
    expect(outbox.send()).toBe(true)
    expect(items()).toMatchObject([{ text: 'look\n\nand then', pictureCount: 2, standing: 'uploading' }])
  })

  it('does not come back when it was typed in first, and its picture is let go', async () => {
    const { outbox, cancel, list, answer, one } = await queued()
    cancel()
    list('sent')
    await answer({ cancelled: false })
    expect(box(outbox)).toEqual({ draft: '', caret: null })
    expect(keys(outbox)).toEqual([])
    expect(one.drop).toHaveBeenCalled()
  })

  it('does not come back when another client took it back, and its picture is let go', async () => {
    const { outbox, list, one } = await queued()
    list('cancelled')
    expect(box(outbox)).toEqual({ draft: '', caret: null })
    expect(one.drop).toHaveBeenCalled()
  })

  it('comes back once the list tells of it, when the answer was lost', async () => {
    const { outbox, cancel, list, fail } = await queued()
    cancel()
    await fail(lost())
    expect(box(outbox).draft).toBe('')
    list('cancelled')
    list('cancelled')
    expect(box(outbox)).toEqual({ draft: 'look', caret: 4 })
    expect(keys(outbox)).toEqual(['a'])
  })

  it('is no longer asked back once the next connection lists it as waiting', async () => {
    const { outbox, fail, items } = open()
    outbox.snapshot([listed(3, 'go on')])
    outbox.cancel(items()[0]?.key ?? '')
    await fail(lost())
    outbox.snapshot([listed(3, 'go on')])
    outbox.event([listed(3, 'go on', 'cancelled')])
    expect(box(outbox).draft).toBe('')
  })

  it('comes back with its text alone where it was sent from elsewhere', async () => {
    const { outbox, answer, items } = open()
    outbox.snapshot([listed(3, 'go on', 'queued', { pictures: ['theirs'] }), listed(4, '', 'queued', { pictures: ['theirs too'] })])
    const [first, second] = items()
    outbox.cancel(first?.key ?? '')
    await answer({ cancelled: true })
    expect(box(outbox)).toEqual({ draft: 'go on', caret: 5 })
    const before = outbox.view.get().back
    outbox.cancel(second?.key ?? '')
    await answer({ cancelled: true })
    expect(outbox.view.get()).toMatchObject({ draft: 'go on', pictures: [], items: [] })
    expect(outbox.view.get().back).toBe(before)
  })

  it('leaves the box its own pictures where there is no room for all', async () => {
    const { outbox, cancel, answer, one } = await queued()
    const own = Array.from({ length: 10 }, (_, index) => `own ${index}`)
    attached(outbox, ...own)
    cancel()
    await answer({ cancelled: true })
    expect(keys(outbox)).toEqual(own)
    expect(one.drop).toHaveBeenCalled()
    expect(outbox.view.get()).toMatchObject({ draft: 'look', trouble: 'A message can have 10 pictures at most.' })
  })

  it('is not lost to a keyboard that goes on with the text from before it', async () => {
    const { outbox, cancel, answer } = await queued()
    outbox.write('and')
    cancel()
    await answer({ cancelled: true })
    outbox.write('and then')
    expect(outbox.view.get().draft).toBe('look\n\nand then')
    // From then on the text is the user's to take out.
    outbox.write('and then this')
    expect(outbox.view.get().draft).toBe('and then this')
  })

  it('can be taken out of the box at once', async () => {
    const { outbox, cancel, answer } = await queued()
    outbox.write('and')
    cancel()
    await answer({ cancelled: true })
    outbox.write('and')
    expect(box(outbox)).toEqual({ draft: 'and', caret: null })
  })

  it('leaves a reply from a notification kept until the user changes the box', async () => {
    const { outbox, cancel, answer } = await queued()
    const used = vi.fn()
    outbox.restore('yes', used)
    cancel()
    await answer({ cancelled: true })
    expect(outbox.view.get()).toMatchObject({ draft: 'look\n\nyes', trouble: 'Your reply was not sent.' })
    expect(used).not.toHaveBeenCalled()
    outbox.restore('yes, both', () => {})
    expect(outbox.view.get().draft).toBe('look\n\nyes, both')
  })
})

describe('what is held of a picture', () => {
  it('is let go when the picture is taken out, or did not fit', () => {
    const { outbox } = open()
    const made = Array.from({ length: 11 }, (_, index) => picture(`${index}`))
    outbox.attach(made.map(({ key }) => key), (key) => made[Number(key)] as (typeof made)[number])
    expect(made.map(({ drop }) => drop.mock.calls.length)).toEqual([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1])
    outbox.detach('3')
    expect(made[3]?.drop).toHaveBeenCalled()
  })

  it('is kept while the message waits, and let go once it was typed in', async () => {
    const { outbox, asked, answer, items } = open()
    outbox.snapshot([])
    const one = picture('a')
    outbox.attach(['a'], () => one)
    outbox.send()
    await settle()
    await answer({ receivedBytes: 10 })
    await answer({ messageId: 1 })
    const { pictures } = asked[1]?.payload as { pictures: string[] }
    outbox.event([listed(1, '', 'queued', { pictures })])
    expect(one.drop).not.toHaveBeenCalled()
    outbox.event([listed(1, '', 'sent', { pictures })])
    expect(one.drop).toHaveBeenCalled()
    expect(items()[0]?.pictures).toEqual([one])
  })

  it('does not hold up what is sent after it once the message is cancelled', async () => {
    const { outbox, asked, send, items } = open()
    let stopped: (body: null) => void = () => {}
    outbox.attach(['a'], (key) => ({
      ...picture(key),
      ready: new Promise((resolve) => (stopped = resolve)),
      drop: () => stopped(null)
    }))
    outbox.send()
    send('go on')
    await settle()
    expect(asked).toEqual([])
    outbox.cancel(items()[0]?.key ?? '')
    await settle()
    expect(asked).toMatchObject([{ channel: 'session:enqueue', payload: { text: 'go on' } }])
  })
})

describe('a session that is resumed', () => {
  it('gives the next one what is in its box, below what did not reach it', async () => {
    const { outbox, host, send, end, answer, shown } = open()
    outbox.snapshot([])
    send('go on')
    await answer({ messageId: 3 })
    outbox.event([listed(3, 'go on')])
    outbox.write('and then this')
    end()
    outbox.event([listed(3, 'go on', 'dropped')])
    const next = new Outbox(host, 9)
    next.write('mine')
    outbox.moveTo(next)
    expect(next.view.get().draft).toBe('go on\n\nand then this\n\nmine')
    expect(outbox.view.get().draft).toBe('')
    expect(shown()).toEqual([])
  })

  it('keeps what may have been sent', () => {
    const { outbox, host, end, shown } = open()
    outbox.snapshot([listed(3, 'go on')])
    end()
    outbox.event([listed(3, 'go on', 'dropped', { unsure: true })])
    const next = new Outbox(host, 9)
    outbox.moveTo(next)
    expect(next.view.get().draft).toBe('')
    expect(shown()).toEqual([['go on', 'dropped']])
  })
})
