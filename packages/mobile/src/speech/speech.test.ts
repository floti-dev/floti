import { expect, it } from 'vitest'
import type { SpeechState } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Cell } from '../../../core/src/chat/store'
import { settle } from '../runtime/testkit'
import { type ChannelListener, type HostRuntime, RequestFailed } from '../runtime/types'
import { PhoneSpeech } from './speech'

const READY: SpeechState = { speech: { standing: { kind: 'ready' }, bytes: 672, here: 672 }, cleanup: null }

function open() {
  const online = (minor = 46) => ({ state: 'online', welcome: { protocol: { major: 4, minor } } })
  const state = new Cell<object>(online())
  const asked: { channel: string; payload: Record<string, unknown> }[] = []
  const does = { request: (channel: string): Promise<unknown> => Promise.resolve(channel === 'speech:finish' ? { heard: 'Load them.', text: 'Load them.' } : { id: 4 }) }
  const listeners = new Set<ChannelListener<'speech:status'>>()
  const host = {
    state,
    request: (channel: string, payload: Record<string, unknown>) => (asked.push({ channel, payload }), does.request(channel)),
    subscribe: (_channel: string, _key: null, listener: ChannelListener<'speech:status'>) => {
      listeners.add(listener)
      return { unsubscribe: () => listeners.delete(listener) }
    }
  } as unknown as HostRuntime
  return { speech: new PhoneSpeech(host), state, online, asked, does, listeners }
}

it('knows how dictation stands on the host, and of none on one that is too old', () => {
  const { speech, listeners, state, online } = open()
  const stops = [speech.follow(), speech.follow()]
  expect(listeners.size).toBe(1)
  const [listener] = listeners
  listener?.snapshot?.(READY)
  expect(speech.state.get()).toBe(READY)
  state.set(online(45))
  listener?.snapshot?.(READY)
  expect(speech.state.get()).toBeNull()
  state.set(online(47))
  listener?.event?.(READY)
  expect(speech.state.get()).toBe(READY)
  listener?.refused?.('unknown channel')
  expect(speech.state.get()).toBeNull()
  stops[0]?.()
  expect(listeners.size).toBe(1)
  stops[1]?.()
  expect(listeners.size).toBe(0)
})

it('sends the sound at a quarter of its size', async () => {
  const { speech, asked } = open()
  const text = speech.begin()
  await text.sound(new Int16Array(1600))
  await expect(text.finish()).resolves.toMatchObject({ text: 'Load them.' })
  expect(asked[0]).toEqual({ channel: 'speech:start', payload: { form: { encoding: 'imaAdpcm', rate: 16_000, channels: 1 } } })
  expect((asked[1]?.payload.sound as Uint8Array).length).toBe(804)
})

it('goes on while the host only looks away, and says that the text is lost with its connection', async () => {
  const { speech, state, online, asked, does } = open()
  const first = state.get()
  const text = speech.begin()
  await text.sound(new Int16Array(1))
  // The phone went to another network, and the same connection may carry on.
  state.set({ state: 'connecting' })
  await text.sound(new Int16Array(1))
  state.set({ ...first })
  await text.sound(new Int16Array(1))
  expect(asked).toHaveLength(4)
  state.set(online())
  await expect(text.sound(new Int16Array(1))).rejects.toThrow('The connection was lost. Say it again.')
  expect(asked).toHaveLength(4)

  const cut = speech.begin()
  await settle()
  does.request = () => Promise.reject(new RequestFailed('offline', null, 'the connection ended'))
  await expect(cut.sound(new Int16Array(1))).rejects.toThrow('The connection was lost.')
  does.request = () => Promise.reject(new RequestFailed('refused', 'refused', 'Speech dictation is off.'))
  await expect(speech.begin().finish()).rejects.toThrow('Speech dictation is off.')
  state.set({ state: 'offline' })
  await expect(speech.begin().finish()).rejects.toThrow('The connection was lost.')
  await settle()
})
