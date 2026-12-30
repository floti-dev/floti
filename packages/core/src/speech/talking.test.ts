import { describe, expect, it, vi } from 'vitest'
import type { SpeechState, SpeechText } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { settle } from '../chat/chat.testkit'
import { Cell } from '../chat/store'
import { type HeardFrom, HOLD_MS, MOST_SECONDS, SHOWN_AFTER_MS, Talking, type TalkingTo, type TalkPlace } from './talking'

type Standing = SpeechState['speech']['standing']
const stands = (standing: Standing, here = 0): SpeechState => ({ speech: { standing, bytes: 672, here }, cleanup: null })
/** What the host answers. */
const written = (text: string, heard = text): SpeechText => ({ text, heard })

function world(standing: Standing = { kind: 'ready' }) {
  let now = 0
  let timer: { at: number; then: () => void } | null = null
  const state = new Cell<SpeechState | null>(stands(standing))
  const sent: number[][] = []
  const does = {
    sound: (piece: Int16Array): Promise<void> => (sent.push([...piece]), Promise.resolve()),
    finish: (): Promise<SpeechText> => Promise.resolve(written('Load them. ')),
    open: (): Promise<unknown> => Promise.resolve()
  }
  const cancel = vi.fn()
  const turnOn = vi.fn(() => Promise.resolve())
  const speech: TalkingTo = {
    state,
    turnOn,
    begin: () => ({ sound: (piece) => does.sound(piece), finish: () => does.finish(), cancel })
  }
  let from: HeardFrom | null = null
  const close = vi.fn(() => {
    // What it had heard and not handed on yet.
    from?.onPiece(new Int16Array([9]))
    return Promise.resolve()
  })
  const open = vi.fn(async (heardFrom: HeardFrom, _cancelled: AbortSignal) => {
    await does.open()
    from = heardFrom
    return { close }
  })
  const lost: string[] = []
  const copy = vi.fn(() => Promise.resolve(true))
  const talking = new Talking({
    speech,
    open,
    lost: (words) => lost.push(words),
    copy,
    now: () => now,
    after: (ms, then) => {
      const mine = { at: now + ms, then }
      timer = mine
      return () => {
        if (timer === mine) timer = null
      }
    }
  })
  const place = (): TalkPlace & { said: string[] } => {
    const said: string[] = []
    return { said, mark: () => 'then', say: (words) => (said.push(words), null), focus: vi.fn() }
  }
  const chat = place()
  const remove = talking.add('chat', chat)
  return {
    talking,
    state,
    does,
    sent,
    cancel,
    turnOn,
    open,
    close,
    lost,
    copy,
    chat,
    remove,
    place,
    pass: (ms: number) => {
      now += ms
      if (timer !== null && timer.at <= now) {
        const { then } = timer
        timer = null
        then()
      }
    },
    hear: (piece: Int16Array = new Int16Array([1, 2])) => from?.onPiece(piece),
    unplug: () => from?.onGone(),
    doing: () => talking.now.get().doing,
    says: () => talking.now.get().says
  }
}

describe('the key', () => {
  it('writes what is said while it is held at the place that had the keyboard', async () => {
    const { talking, chat, sent, close, pass, hear, doing } = world()
    talking.press('key', 'chat')
    await settle()
    hear()
    pass(SHOWN_AFTER_MS)
    expect(doing()).toBe('listening')
    pass(HOLD_MS)
    talking.release('key')
    expect(doing()).toBe('writing')
    await settle()
    // The last of the sound came with the microphone closing, and all of it went before the words were asked for.
    expect(close).toHaveBeenCalledOnce()
    expect(sent).toEqual([[1, 2], [9]])
    expect(chat.said).toEqual(['Load them.'])
    expect(doing()).toBe('rest')
    expect(talking.isOn).toBe(false)
  })

  it('shows nothing and throws all away when it was for a shortcut', async () => {
    const { talking, chat, cancel, open, pass, doing } = world()
    talking.press('key', 'chat')
    pass(SHOWN_AFTER_MS - 1)
    talking.otherKey()
    pass(SHOWN_AFTER_MS)
    talking.release('key')
    await settle()
    expect(doing()).toBe('rest')
    expect(cancel).toHaveBeenCalledOnce()
    expect(open.mock.calls[0]?.[1].aborted).toBe(true)
    expect(chat.said).toEqual([])
  })

  it('keeps it on after a short press until the next one, which a shortcut meanwhile is not', async () => {
    const { talking, chat, pass, doing } = world()
    talking.press('key', 'chat')
    pass(HOLD_MS - 1)
    talking.release('key')
    expect(doing()).toBe('listening')
    pass(5000)
    talking.press('key', 'chat')
    talking.otherKey()
    talking.release('key')
    expect(doing()).toBe('listening')
    // Wherever the keyboard is by then.
    talking.press('key', null)
    expect(doing()).toBe('listening')
    talking.release('key')
    await settle()
    expect(chat.said).toEqual(['Load them.'])
  })

  it('never stays on when the keyboard left while it was down', async () => {
    const { talking, chat, pass, doing } = world()
    talking.press('key', 'chat')
    pass(SHOWN_AFTER_MS)
    talking.leave()
    expect(doing()).toBe('rest')
    talking.press('key', 'chat')
    pass(HOLD_MS)
    talking.leave()
    await settle()
    expect(chat.said).toEqual(['Load them.'])
    expect(talking.isOn).toBe(false)
  })

  it('leaves it on as somebody looks elsewhere after a short press', () => {
    const { talking, doing } = world()
    talking.press('key', 'chat')
    talking.release('key')
    talking.leave()
    expect(doing()).toBe('listening')
  })

  it('does nothing with nowhere to talk, or while Speech dictation is off', () => {
    const { talking, state, open, says } = world()
    talking.press('key', null)
    state.set(stands({ kind: 'off' }))
    talking.press('key', 'chat')
    expect(open).not.toHaveBeenCalled()
    expect(says()).toBeNull()
  })
})

describe('the microphone', () => {
  it('listens at once, for as long as it is held or until it is pressed again', async () => {
    const { talking, chat, pass, doing } = world()
    talking.press('button', 'chat')
    expect(doing()).toBe('listening')
    expect(chat.focus).toHaveBeenCalledOnce()
    pass(HOLD_MS)
    talking.release('button')
    await settle()
    talking.press('button', 'chat')
    talking.release('button')
    expect(doing()).toBe('listening')
    talking.press('button', 'chat')
    expect(doing()).toBe('writing')
    talking.release('button')
    await settle()
    expect(chat.said).toEqual(['Load them.', 'Load them.'])
  })

  it('is on or off with each press from the keyboard', async () => {
    const { talking, chat, doing } = world()
    talking.toggle('chat')
    talking.release('button')
    expect(doing()).toBe('listening')
    talking.toggle('chat')
    await settle()
    expect(chat.said).toEqual(['Load them.'])
  })

  it('offers Speech dictation while that is off, with its size, and turns it on', () => {
    const { talking, state, turnOn, says } = world({ kind: 'off' })
    talking.press('button', 'chat')
    expect(says()).toEqual({ what: 'offer', bytes: 672 })
    // A second press puts it away.
    talking.press('button', 'chat')
    expect(says()).toBeNull()
    state.set(stands({ kind: 'off' }, 672))
    talking.press('button', 'chat')
    expect(says()).toEqual({ what: 'offer', bytes: null })
    talking.turnOn()
    expect(turnOn).toHaveBeenCalledOnce()
    expect(says()).toBeNull()
  })

  it('puts the offer away once it was turned on elsewhere, and says nothing while it downloads', () => {
    const { talking, state, says } = world({ kind: 'off' })
    talking.press('button', 'chat')
    state.set(stands({ kind: 'downloading' }, 214))
    expect(says()).toBeNull()
    talking.press('button', 'chat')
    expect(says()).toBeNull()
  })

  it('says why Speech dictation is not there, and that it was not turned on', async () => {
    const { talking, turnOn, says } = world({ kind: 'failed', why: 'The disk is full.' })
    talking.press('button', 'chat')
    expect(says()).toEqual({ what: 'trouble', text: 'The disk is full.', canRetry: true })
    turnOn.mockRejectedValueOnce(new Error('The host is away.'))
    talking.turnOn()
    await settle()
    expect(says()).toEqual({ what: 'trouble', text: 'The host is away.', canRetry: true })
  })
})

describe('what is said', () => {
  it('is thrown away with Escape or the cross, while it is written down too', async () => {
    const { talking, chat, does, cancel, doing } = world()
    talking.toggle('chat')
    talking.discard()
    expect(doing()).toBe('rest')
    let answer: (words: SpeechText) => void = () => undefined
    does.finish = () => new Promise((resolve) => (answer = resolve))
    talking.toggle('chat')
    talking.finish()
    await settle()
    talking.discard()
    answer(written('Load them.'))
    await settle()
    expect(cancel).toHaveBeenCalledTimes(2)
    expect(chat.said).toEqual([])
  })

  it('is thrown away at once while the microphone is still on its way', () => {
    const { talking, does, open, cancel, doing } = world()
    does.open = () => new Promise(() => undefined)
    talking.toggle('chat')
    talking.finish()
    talking.discard()
    expect(open.mock.calls[0]?.[1].aborted).toBe(true)
    expect(cancel).toHaveBeenCalledOnce()
    expect(doing()).toBe('rest')
    talking.toggle('chat')
    expect(open).toHaveBeenCalledTimes(2)
  })

  it('goes with the text before it was improved, from a host that improves', async () => {
    const { talking, chat, state, does } = world()
    const say = vi.spyOn(chat, 'say')
    const talk = async (text: SpeechText): Promise<unknown> => {
      does.finish = () => Promise.resolve(text)
      talking.toggle('chat')
      talking.finish()
      await settle()
      return say.mock.lastCall?.[2]
    }
    // There it is what the speech model wrote, before the rules.
    expect(await talk(written('Load them.', 'um load them'))).toBeNull()
    state.set({ ...stands({ kind: 'ready' }), cleanup: { standing: { kind: 'ready' }, bytes: 1, here: 1 } })
    expect(await talk(written('Load them.', 'So load them. '))).toBe('So load them.')
    expect(await talk(written('Load them. ', 'Load them.'))).toBeNull()
  })

  it('is one at a time: nothing begins while it is written down', async () => {
    const { talking, open } = world()
    talking.toggle('chat')
    talking.finish()
    talking.press('button', 'chat')
    talking.press('key', 'chat')
    await settle()
    expect(open).toHaveBeenCalledOnce()
  })

  it('goes where the talking began, and is written down when that place goes', async () => {
    const { talking, chat, place, remove, doing } = world()
    const terminal = place()
    talking.add('terminal', terminal)
    talking.toggle('chat')
    // Drawn anew in the same moment, it goes on.
    remove()
    const again = talking.add('chat', chat)
    await settle()
    expect(doing()).toBe('listening')
    again()
    await settle()
    expect(chat.said).toEqual(['Load them.'])
    expect(terminal.said).toEqual([])
    expect(talking.isOn).toBe(false)
  })

  it('says what went wrong once its place is seen again, until it is talked into', async () => {
    const { talking, chat, does, place, remove } = world()
    const terminal = place()
    does.finish = () => Promise.reject(new Error('The connection was lost.'))
    talking.toggle('chat')
    remove()
    await settle()
    talking.add('terminal', terminal)
    expect(talking.now.get().says).toBeNull()
    const again = talking.add('chat', chat)
    expect(talking.now.get()).toMatchObject({ place: 'chat', says: { what: 'trouble', text: 'The connection was lost.' } })
    talking.away()
    again()
    talking.add('chat', chat)
    expect(talking.now.get().says).toBeNull()
  })

  it('is written down when the microphone is unplugged, and before it is more than the host takes', async () => {
    const { talking, chat, unplug, hear } = world()
    talking.toggle('chat')
    await settle()
    unplug()
    await settle()
    talking.toggle('chat')
    await settle()
    hear(new Int16Array(16_000 * MOST_SECONDS))
    await settle()
    expect(chat.said).toHaveLength(2)
  })

  it.each([
    ['the microphone cannot be opened', (does: ReturnType<typeof world>['does']) => (does.open = () => Promise.reject(new Error('There is no microphone.'))), 'There is no microphone.'],
    ['the host refuses the sound', (does: ReturnType<typeof world>['does']) => (does.sound = () => Promise.reject(new Error('Speech dictation is off.'))), 'Speech dictation is off.'],
    ['the engine stops', (does: ReturnType<typeof world>['does']) => (does.finish = () => Promise.reject(new Error('Speech dictation stopped working on that recording. Try again.'))), 'Speech dictation stopped working on that recording. Try again.'],
    ['nothing was heard', (does: ReturnType<typeof world>['does']) => (does.finish = () => Promise.resolve(written(' '))), 'Nothing was heard.']
  ])('is not there when %s, which is said where it would have gone', async (_what, breaks, text) => {
    const { talking, does, chat, hear, says } = world()
    breaks(does)
    talking.toggle('chat')
    await settle()
    hear()
    talking.finish()
    await settle()
    expect(says()).toEqual({ what: 'trouble', text, canRetry: false })
    expect(chat.said).toEqual([])
    expect(talking.isOn).toBe(false)
    // The next press begins anew.
    talking.away()
    expect(says()).toBeNull()
  })
})

describe('words that find no place', () => {
  function refused() {
    const made = world()
    const say = vi.fn<TalkPlace['say']>(() => 'Not typed. A question came up.')
    made.chat.say = say
    const talk = async (): Promise<void> => {
      made.talking.toggle('chat')
      made.talking.finish()
      await settle()
    }
    return { ...made, say, talk }
  }
  const NOTICE = { what: 'lost', text: 'Not typed. A question came up.', words: 'Load them.' }

  it('are told with why, and are copied when that is asked for', async () => {
    const { talking, talk, say, says, copy, lost } = refused()
    await talk()
    // What the place was as the talking began goes with them.
    expect(say).toHaveBeenCalledExactlyOnceWith('Load them.', 'then', null)
    expect(says()).toEqual(NOTICE)
    expect(copy).not.toHaveBeenCalled()
    talking.copy()
    await settle()
    expect(copy).toHaveBeenCalledExactlyOnceWith('Load them.')
    expect(says()).toBeNull()
    expect(lost).toEqual([])
  })

  it('stay when they could not be copied', async () => {
    const { talking, talk, says, copy } = refused()
    await talk()
    copy.mockResolvedValueOnce(false)
    talking.copy()
    await settle()
    expect(says()).toEqual({ ...NOTICE, text: 'They could not be copied.' })
    copy.mockRejectedValueOnce(new Error('gone'))
    talking.copy()
    await settle()
    expect(says()).toMatchObject({ words: 'Load them.' })
  })

  it('are kept elsewhere when the notice goes any way but by the user’s own click', async () => {
    const { talking, talk, remove, lost, says } = refused()
    await talk()
    talking.away()
    expect(lost).toHaveLength(1)
    await talk()
    talking.toggle('chat')
    expect(lost).toHaveLength(2)
    talking.discard()
    await talk()
    remove()
    await settle()
    expect(lost).toHaveLength(3)
    expect(says()).toBeNull()
  })

  it('are kept elsewhere at once when the place is gone, and nowhere once they are thrown away', async () => {
    const { talking, talk, remove, lost } = refused()
    await talk()
    talking.drop()
    expect(lost).toEqual([])
    talking.toggle('chat')
    remove()
    await settle()
    expect(lost).toEqual(['Load them.'])
  })
})
