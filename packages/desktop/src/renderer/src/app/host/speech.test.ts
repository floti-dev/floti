import { expect, it, vi } from 'vitest'
import { FakeConnection, reconnectingReach } from '../../../../../test/fake-connection'
import type { SpeechState } from '../../../../shared/host/protocol'
import { createHostSpeech } from './speech'

const READY: SpeechState = { speech: { standing: { kind: 'ready' }, bytes: 672, here: 672 }, cleanup: null }

async function open() {
  const connection = new FakeConnection()
  connection.answer('speech:start', () => ({ id: 4 })).answer('speech:finish', () => ({ heard: 'load them', text: 'Load them.' }))
  const reach = reconnectingReach(connection)
  const log = vi.fn()
  const speech = createHostSpeech(reach, log)
  await reach.connection()
  return { connection, reach, log, speech }
}

it('knows how it stands while the host is there', async () => {
  const { connection, reach, speech } = await open()
  expect(speech.state.get()).toBeNull()
  connection.snapshot('speech:status', READY)
  expect(speech.state.get()).toEqual(READY)
  reach.lose({ planned: false, restarts: true })
  expect(speech.state.get()).toBeNull()
})

it('has none on a host that knows no Speech dictation', async () => {
  const { connection, speech } = await open()
  connection.snapshot('speech:status', READY)
  connection.subscriptions.get('speech:status')?.error?.({ message: 'no such channel' } as never)
  expect(speech.state.get()).toBeNull()
})

it('turns it on and off', async () => {
  const { connection, speech } = await open()
  await speech.turnOn()
  await speech.turnOn('cleanup')
  await speech.turnOff('cleanup', false)
  await speech.turnOff('speech', true)
  expect(connection.payloads('speech:turnOn')).toEqual([{ part: 'speech' }, { part: 'cleanup' }])
  expect(connection.payloads('speech:turnOff')).toEqual([
    { part: 'cleanup', remove: false },
    { part: 'speech', remove: true }
  ])
})

it('sends a text’s sound and has it written down, on the connection it began on', async () => {
  const { connection, reach, speech } = await open()
  const text = speech.begin()
  const piece = new Int16Array([513])
  await text.sound(piece)
  await reach.reconnect(new FakeConnection())
  await expect(text.finish()).resolves.toEqual({ heard: 'load them', text: 'Load them.' })
  expect(connection.sent.slice(-3)).toEqual([
    { channel: 'speech:start', payload: { form: { encoding: 'pcm16', rate: 16_000, channels: 1 } } },
    { channel: 'speech:sound', payload: { id: 4, sound: new Uint8Array([1, 2]) } },
    { channel: 'speech:finish', payload: { id: 4 } }
  ])
})

it('says why a text could not begin to whoever goes on with it, and to nobody who throws it away', async () => {
  const { connection, speech, log } = await open()
  connection.answer('speech:start', () => {
    throw new Error('Speech dictation is off.')
  })
  const text = speech.begin()
  await expect(text.sound(new Int16Array(1))).rejects.toThrow('Speech dictation is off.')
  text.cancel()
  await Promise.resolve()
  expect(log).not.toHaveBeenCalled()
})
