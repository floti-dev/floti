import { describe, expect, it, vi } from 'vitest'
import type {
  ConversationBlock,
  ConversationPictureRequest,
  PicturePiece,
  SessionPictureRequest
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Cell } from '../runtime/store'
import { FakeClock, settle } from '../runtime/testkit'
import { type HostRuntime, type HostState, RequestFailed } from '../runtime/types'
import { rowsOf } from '../session/chat/rows'
import { boxOf, fitted, inSight, THUMB, thumbMost } from './box'
import { Limited } from './limited'
import { type Drawn, Loader } from './loader'
import { picturesOf } from './of'
import { PREPARE_LIMIT, Preparing } from './preparing'
import { hostTakesPictures, sessionTakesPictures } from './takes'
import { upload } from './upload'
import { held, toggled, WHOLE, zoomed } from './zoom'

const ONLINE = { state: 'online' } as HostState
const AWAY = { state: 'offline' } as HostState
const lost = () => new RequestFailed('offline', null, 'the connection ended')
const refused = (why: string) => new RequestFailed('refused', 'failed', why)
const MOST = { width: 100, height: 100, pixels: 10_000 }
const MB = 1024 * 1024

describe('a thumbnail’s box', () => {
  it('has the picture’s shape before it is there, within limits, and one size when that is not known', () => {
    expect(boxOf({ width: 1080, height: 1080 })).toEqual({ width: THUMB, height: THUMB })
    expect(boxOf({ width: 3000, height: 100 })).toEqual({ width: 240, height: THUMB })
    expect(boxOf({ width: 100, height: 3000 })).toEqual({ width: 56, height: THUMB })
    expect(boxOf({})).toEqual({ width: THUMB, height: THUMB })
  })

  it('is filled at the pixels it is shown at', () => {
    expect(thumbMost({ width: 1000, height: 1000 }, 2)).toMatchObject({ width: 264, height: 264 })
    // A long one fills the width of its box, and is no more than a few boxes in all.
    const long = thumbMost({ width: 1000, height: 10_000 }, 2)
    expect(long.width).toBe(112)
    expect(long.pixels).toBe(3 * 112 * 264)
  })

  it('knows which of a row are in sight', () => {
    expect(inSight([100, 100, 100], 10, 0, 105)).toEqual([true, false, false])
    expect(inSight([100, 100, 100], 10, 105, 120)).toEqual([false, true, true])
    expect(inSight([100], 10, 0, 0)).toEqual([false])
  })
})

describe('the pictures of a row', () => {
  it('are those of all its blocks, a run’s in the order of its calls', () => {
    const tool = (id: string, pictures?: { type: string; width?: number; height?: number }[]) =>
      ({ kind: 'tool', id, at: 1, name: 'Read', summary: '', state: 'done', output: null, pictures }) as unknown as ConversationBlock
    const png = { type: 'image/png', width: 4, height: 3 }
    const [run] = rowsOf([tool('a', [png, { type: 'image/png' }]), tool('b'), tool('c', [png])], [])
    expect(run && picturesOf(run)).toEqual([
      { blockId: 'a', index: 0, width: 4, height: 3 },
      { blockId: 'a', index: 1, width: undefined, height: undefined },
      { blockId: 'c', index: 0, width: 4, height: 3 }
    ])
  })
})

describe('a picture looked at closely', () => {
  const page = { width: 400, height: 800 }
  const shown = fitted({ width: 1000, height: 500 }, page)

  it('is whole at first, and never leaves the page', () => {
    expect(shown).toEqual({ width: 400, height: 200 })
    expect(held({ scale: 0.4, x: 90, y: 90 }, shown, page)).toEqual(WHOLE)
    expect(held({ scale: 2, x: 900, y: 900 }, shown, page)).toEqual({ scale: 2, x: 200, y: 0 })
    expect(held({ scale: 99, x: 0, y: 0 }, shown, page).scale).toBe(6)
  })

  it('keeps under the finger what was there', () => {
    const { scale, x } = zoomed({ scale: 1, x: 0, y: 0 }, 3, { x: 100, y: 0 })
    expect(100 * scale + x).toBe(100)
  })

  it('comes closer at a double tap, and goes back at the next', () => {
    const close = toggled(WHOLE, { x: 0, y: 0 }, shown, page)
    expect(close.scale).toBe(2.5)
    expect(toggled(close, { x: 0, y: 0 }, shown, page)).toEqual(WHOLE)
    // A long screenshot fills the page’s width, so that it can be read.
    expect(toggled(WHOLE, { x: 0, y: 0 }, fitted({ width: 1000, height: 8000 }, page), page).scale).toBe(4)
  })
})

describe('what is kept up to a limit', () => {
  it('drops what was used longest ago', () => {
    const dropped: string[] = []
    const kept = new Limited<string>(10, (value) => dropped.push(value))
    kept.put('a', 'A', 4)
    kept.put('b', 'B', 4)
    kept.get('a')
    kept.put('c', 'C', 4)
    expect(dropped).toEqual(['B'])
    expect(kept.bytes).toBe(8)
    kept.put('d', 'D', 11)
    expect(dropped).toEqual(['B', 'A', 'C', 'D'])
    expect(kept.bytes).toBe(0)
  })
})

function loading({ side = 100 } = {}) {
  const state = new Cell<HostState>(ONLINE)
  const asked: { at: ConversationPictureRequest; answer: (piece: PicturePiece) => void; fail: (error: Error) => void }[] = []
  const released = vi.fn()
  const decode = vi.fn((_bytes: Uint8Array): Promise<Drawn> => Promise.resolve({ width: side, height: side, release: released }))
  const loader = new Loader<Drawn>({
    nameOf: ({ sessionId, blockId, index }) => `${sessionId} ${blockId} ${index}`,
    ask: ({ sessionId: hostSessionId, blockId, index }, offset) =>
      new Promise((answer, fail) => asked.push({ at: { hostSessionId, blockId, index, offset }, answer, fail })),
    state,
    decode
  })
  const at = (index: number) => ({ sessionId: 7, blockId: 'b', index })
  return {
    state,
    asked,
    released,
    decode,
    want: (index: number) => loader.want(at(index), MOST),
    shown: (index: number) => loader.shown(at(index), MOST).get(),
    piece: async (request: number, bytes: number[], totalBytes = bytes.length) => {
      asked[request]?.answer({ type: 'image/png', totalBytes, body: new Uint8Array(bytes) } as PicturePiece)
      await settle()
    },
    fail: async (request: number, error: Error) => {
      asked[request]?.fail(error)
      await settle()
    }
  }
}

describe('a picture of the chat', () => {
  it('is read in pieces and decoded once it is whole', async () => {
    const { asked, want, shown, piece, decode } = loading()
    want(0)
    expect(asked[0]?.at).toEqual({ hostSessionId: 7, blockId: 'b', index: 0, offset: 0 })
    await piece(0, [1, 2, 3], 5)
    expect(asked[1]?.at.offset).toBe(3)
    expect(shown(0).state).toBe('waiting')
    await piece(1, [4, 5], 5)
    expect([...(decode.mock.calls[0]?.[0] ?? [])]).toEqual([1, 2, 3, 4, 5])
    expect(shown(0).state).toBe('shown')
  })

  it('is read when it is looked at, three at a time, the last looked at first', async () => {
    const { asked, want, piece } = loading()
    for (const index of [0, 1, 2, 3, 4]) want(index)
    expect(asked.map(({ at }) => at.index)).toEqual([0, 1, 2])
    await piece(0, [1])
    expect(asked.map(({ at }) => at.index)).toEqual([0, 1, 2, 4])
  })

  it('is left between two pieces once it is scrolled away, and read again when it is back', async () => {
    const { asked, want, shown, piece } = loading()
    const leave = want(0)
    leave()
    await piece(0, [1], 2)
    expect(asked).toHaveLength(1)
    want(0)
    expect(asked[1]?.at.offset).toBe(0)
    await piece(1, [1, 2])
    expect(shown(0).state).toBe('shown')
  })

  it('waits while the host is away, and is read once it is back', async () => {
    const { state, asked, want, shown, fail, piece } = loading()
    want(0)
    await fail(0, lost())
    // Asking the same dead connection would come to the same.
    expect(asked).toHaveLength(1)
    state.set(AWAY)
    expect(shown(0).state).toBe('waiting')
    state.set({ ...ONLINE })
    await piece(1, [1])
    expect(shown(0).state).toBe('shown')
  })

  it('is read again when one connection took the place of another', async () => {
    const { state, asked, want, fail } = loading()
    want(0)
    state.set({ ...ONLINE })
    await fail(0, lost())
    expect(asked).toHaveLength(2)
  })

  it('says why it is not there in the host’s words, and in its own when it cannot be drawn', async () => {
    const { want, shown, fail, piece, decode } = loading()
    want(0)
    await fail(0, refused('The picture is no longer there.'))
    expect(shown(0)).toEqual({ state: 'refused', reason: 'The picture is no longer there.' })
    decode.mockRejectedValueOnce(new Error('not a picture'))
    want(1)
    await piece(1, [1])
    expect(shown(1)).toEqual({ state: 'refused', reason: 'The picture could not be shown.' })
  })

  it('is asked for once more after a reconnect when it was refused', async () => {
    const { state, asked, want, shown, fail } = loading()
    const welcomed = () => ({ state: 'online', welcome: {} }) as HostState
    const first = welcomed()
    state.set(first)
    want(0)
    await fail(0, refused('The picture is no longer there.'))
    // The same connection, which was only asked whether it still answers.
    state.set(AWAY)
    state.set({ ...first })
    expect(asked).toHaveLength(1)
    state.set(welcomed())
    expect(asked).toHaveLength(2)
    await fail(1, refused('The picture is no longer there.'))
    expect(asked).toHaveLength(2)
    expect(shown(0).state).toBe('refused')
  })

  it('is given up when its pieces do not fit together, or never end', async () => {
    const { want, shown, piece } = loading()
    want(0)
    await piece(0, [1], 3)
    await piece(1, [2], 9)
    expect(shown(0).state).toBe('refused')
    want(1)
    await piece(2, [], 3)
    expect(shown(1).state).toBe('refused')
    want(2)
    await piece(3, [1], 11 * MB)
    expect(shown(2).state).toBe('refused')
  })

  it('keeps what nobody looks at within its limit, and never drops what is looked at', async () => {
    // 16 MB each when decoded.
    const { want, shown, piece, released } = loading({ side: 2048 })
    const leaves = [want(0), want(1), want(2)]
    for (const request of [0, 1, 2]) await piece(request, [1])
    expect(released).not.toHaveBeenCalled()
    leaves[0]?.()
    leaves[1]?.()
    expect(released).not.toHaveBeenCalled()
    leaves[2]?.()
    expect(released).toHaveBeenCalledTimes(1)
    expect([shown(0).state, shown(1).state, shown(2).state]).toEqual(['waiting', 'shown', 'shown'])
  })
})

describe('a picture on its way to the host', () => {
  const BODY = new Uint8Array(600 * 1024)
  function sending() {
    const state = new Cell<HostState>(ONLINE)
    const asked: { payload: SessionPictureRequest; answer: (value: unknown) => void; fail: (error: Error) => void }[] = []
    const host = {
      state,
      request: (_channel: string, payload: SessionPictureRequest) =>
        new Promise((answer, fail) => asked.push({ payload, answer, fail }))
    } as unknown as HostRuntime
    const stop = new AbortController()
    const done = upload(host, 7, 'p1', BODY, stop.signal)
    const answer = async (receivedBytes: number) => {
      asked.at(-1)?.answer({ receivedBytes })
      await settle()
    }
    const fail = async (error: Error) => {
      asked.at(-1)?.fail(error)
      await settle()
    }
    return { state, asked, stop, done, answer, fail, offsets: () => asked.map(({ payload }) => payload.offset) }
  }

  it('goes in pieces, on from where the host says', async () => {
    const { asked, done, answer, offsets } = sending()
    await settle()
    expect(asked[0]?.payload).toMatchObject({ hostSessionId: 7, uploadId: 'p1', offset: 0, totalBytes: BODY.length })
    expect(asked[0]?.payload.body.length).toBe(256 * 1024)
    await answer(100_000)
    await answer(BODY.length)
    expect(offsets()).toEqual([0, 100_000])
    expect(await done).toBe(true)
  })

  it('waits while the host is away and goes on where it was', async () => {
    const { state, done, answer, fail, offsets } = sending()
    await settle()
    await answer(262_144)
    await fail(lost())
    state.set(AWAY)
    await settle()
    expect(offsets()).toEqual([0, 262_144])
    state.set({ ...ONLINE })
    await settle()
    expect(offsets()).toEqual([0, 262_144, 262_144])
    await answer(BODY.length)
    expect(await done).toBe(true)
  })

  it('begins once more when the host has nothing of it any more', async () => {
    const { done, answer, fail, offsets } = sending()
    await settle()
    await answer(262_144)
    await fail(refused('The host no longer has the start of the picture.'))
    expect(offsets()).toEqual([0, 262_144, 0])
    await answer(262_144)
    const why = expect(done).rejects.toThrow('no longer has')
    await fail(refused('The host no longer has the start of the picture.'))
    await why
  })

  it('stops when it is told to, on its way or while the host is away', async () => {
    const { state, stop, done, fail, asked } = sending()
    await settle()
    await fail(lost())
    state.set(AWAY)
    await settle()
    stop.abort()
    expect(await done).toBe(false)
    expect(asked).toHaveLength(1)
  })
})

describe('a picture that is made ready', () => {
  function preparing() {
    const clock = new FakeClock()
    const asked: { address: string; answer: (body: Uint8Array) => void }[] = []
    const discard = vi.fn()
    const made = new Preparing({
      prepare: (address) => new Promise((answer) => asked.push({ address, answer })),
      discard,
      clock
    })
    return { clock, discard, asked: () => asked.map(({ address }) => address), answers: asked, begin: (address: string) => made.begin(address) }
  }

  it('has its turn after the one before it', async () => {
    const { begin, asked, answers } = preparing()
    const [one, two] = [begin('a'), begin('b')]
    await settle()
    expect(asked()).toEqual(['a'])
    answers[0]?.answer(new Uint8Array(3))
    expect((await one.ready)?.length).toBe(3)
    await settle()
    expect(asked()).toEqual(['a', 'b'])
    answers[1]?.answer(new Uint8Array(4))
    expect((await two.ready)?.length).toBe(4)
  })

  it('has a time limit, after which the next has its turn', async () => {
    const { clock, begin, asked } = preparing()
    const one = begin('a')
    begin('b')
    await settle()
    await clock.step(PREPARE_LIMIT - 1)
    expect(asked()).toEqual(['a'])
    await clock.step(1)
    expect(await one.ready).toBeNull()
    await settle()
    expect(asked()).toEqual(['a', 'b'])
  })

  it('is waited for no more once it is dropped, and its file is deleted at once', async () => {
    const { begin, asked, discard } = preparing()
    const [one, two] = [begin('a'), begin('b')]
    await settle()
    const waited = one.ready
    one.drop()
    two.drop()
    two.drop()
    expect(await waited).toBeNull()
    expect(discard.mock.calls).toEqual([['a'], ['b']])
    expect(asked()).toEqual(['a'])
  })

  it('lets go of its bytes when it is dropped', async () => {
    const { begin, answers } = preparing()
    const one = begin('a')
    await settle()
    answers[0]?.answer(new Uint8Array(3))
    expect(await one.ready).not.toBeNull()
    one.drop()
    expect(await one.ready).toBeNull()
  })
})

describe('which sessions take pictures', () => {
  it('those with an agent, on a host that knows of them', () => {
    const at = (major: number, minor: number) => hostTakesPictures({ protocol: { major, minor } })
    expect([at(4, 18), at(4, 19), at(5, 0)]).toEqual([false, true, true])
    expect(sessionTakesPictures({ command: null, backend: 'claude-code' })).toBe(true)
    expect(sessionTakesPictures({ command: 'pnpm dev', backend: 'shell' })).toBe(false)
    // One a person started has no command line of its own on the wire.
    expect(sessionTakesPictures({ command: null, backend: 'shell' })).toBe(false)
  })
})
