import { describe, expect, it } from 'vitest'
import type { SessionPictureRequest } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { settle } from './chat.testkit'
import { type ChatHost, RequestFailed } from './host'
import { Cell } from './store'
import { upload } from './upload'

type State = ReturnType<ChatHost['state']['get']>

const ONLINE = { state: 'online' } as State
const AWAY = { state: 'offline' } as State
const lost = () => new RequestFailed('offline', null, 'the connection ended')
const refused = (why: string) => new RequestFailed('refused', 'failed', why)

describe('a picture on its way to the host', () => {
  const BODY = new Uint8Array(600 * 1024)
  function sending() {
    const state = new Cell<State>(ONLINE)
    const asked: { payload: SessionPictureRequest; answer: (value: unknown) => void; fail: (error: Error) => void }[] = []
    const host = {
      state,
      request: (_channel: string, payload: SessionPictureRequest) =>
        new Promise((answer, fail) => asked.push({ payload, answer, fail }))
    } as unknown as ChatHost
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
