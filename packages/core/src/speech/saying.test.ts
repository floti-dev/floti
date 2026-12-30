import { expect, it } from 'vitest'
import { settle } from '../chat/chat.testkit'
import { type AskSpeech, PCM16, sayTo } from './saying'

function host() {
  const asked: { channel: string; payload: unknown; answer: (value?: unknown) => void; fail: (why: string) => void }[] = []
  const ask = ((channel: string, payload: unknown) =>
    new Promise<unknown>((answer, fail) => asked.push({ channel, payload, answer, fail: (why) => fail(new Error(why)) }))) as unknown as AskSpeech
  return { ask, asked, sounds: () => asked.filter(({ channel }) => channel === 'speech:sound').map(({ payload }) => [...(payload as { sound: Uint8Array }).sound]) }
}

it('has one piece on its way at a time, and sends what is heard meanwhile as the next', async () => {
  const { ask, asked, sounds } = host()
  const text = sayTo(Promise.resolve(ask), PCM16)
  // Said before the host has answered that it began.
  void text.sound(new Int16Array([1]))
  void text.sound(new Int16Array([2]))
  await settle()
  expect(asked.map(({ channel, payload }) => [channel, payload])).toEqual([['speech:start', { form: { encoding: 'pcm16', rate: 16_000, channels: 1 } }]])
  asked[0]?.answer({ id: 4 })
  await settle()
  expect(sounds()).toEqual([[1, 0, 2, 0]])
  void text.sound(new Int16Array([3]))
  const last = text.sound(new Int16Array([4]))
  await settle()
  expect(sounds()).toHaveLength(1)
  asked[1]?.answer()
  await settle()
  expect(sounds()[1]).toEqual([3, 0, 4, 0])
  asked[2]?.answer()
  await last
  const finished = text.finish()
  await settle()
  expect(asked[3]).toMatchObject({ channel: 'speech:finish', payload: { id: 4 } })
  asked[3]?.answer({ heard: 'load them', text: 'Load them.' })
  await expect(finished).resolves.toEqual({ heard: 'load them', text: 'Load them.' })
})

it('sends no more once a piece did not get there', async () => {
  const { ask, asked, sounds } = host()
  const text = sayTo(Promise.resolve(ask), PCM16)
  const first = text.sound(new Int16Array([1]))
  await settle()
  asked[0]?.answer({ id: 4 })
  await settle()
  asked[1]?.fail('gone')
  await expect(first).rejects.toThrow('gone')
  await expect(text.sound(new Int16Array([2]))).rejects.toThrow('gone')
  expect(sounds()).toHaveLength(1)
})

it('sends what is long in parts the host takes', async () => {
  const { ask, asked } = host()
  const text = sayTo(Promise.resolve(ask), PCM16)
  void text.sound(new Int16Array(160_001))
  await settle()
  asked[0]?.answer({ id: 4 })
  await settle()
  asked[1]?.answer()
  await settle()
  expect(asked.slice(1).map(({ payload }) => (payload as { sound: Uint8Array }).sound.length)).toEqual([320_000, 2])
})

it('sends no more once it was thrown away, not even the rest of what it was at', async () => {
  const { ask, asked, sounds } = host()
  const text = sayTo(Promise.resolve(ask), PCM16)
  void text.sound(new Int16Array(160_001))
  await settle()
  asked[0]?.answer({ id: 4 })
  await settle()
  void text.sound(new Int16Array([1]))
  text.cancel()
  void text.sound(new Int16Array([2]))
  asked[1]?.answer()
  await settle()
  expect(sounds()).toHaveLength(1)
  expect(asked.at(-1)).toMatchObject({ channel: 'speech:cancel', payload: { id: 4 } })
})
