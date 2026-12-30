import { expect, it, vi } from 'vitest'
import type { SpeechState } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Cell } from '../../../core/src/chat/store'
import { Talking } from '../../../core/src/speech/talking'
import { settle } from '../runtime/testkit'
import { Presses } from './presses'

type Standing = SpeechState['speech']['standing']
const stands = (standing: Standing): SpeechState => ({ speech: { standing, bytes: 672, here: 0 }, cleanup: null })

function open(standing: Standing = { kind: 'ready' }) {
  const state = new Cell<SpeechState | null>(stands(standing))
  const talking = new Talking({
    speech: {
      state,
      turnOn: () => Promise.resolve(),
      begin: () => ({ sound: () => Promise.resolve(), finish: () => Promise.resolve({ heard: 'Load them.', text: 'Load them.' }), cancel: () => {} })
    },
    open: () => Promise.resolve({ close: () => Promise.resolve() }),
    lost: vi.fn(),
    copy: () => Promise.resolve(true),
    now: () => 0,
    after: () => () => {}
  })
  const said: string[] = []
  talking.add('chat', { mark: () => null, say: (words) => (said.push(words), null), focus: () => {} })
  const ask = vi.fn(() => Promise.resolve(true))
  const onOffer = vi.fn()
  const now = { connection: 1 }
  const presses = new Presses({ speech: { state }, talking, box: 'chat', ask, connection: () => now.connection, onOffer })
  return { presses, talking, ask, onOffer, said, now, doing: () => talking.now.get().doing }
}

it('asks for the microphone at the first press that would listen, and then listens until the next', async () => {
  const { presses, ask, said, doing } = open()
  expect(ask).not.toHaveBeenCalled()
  presses.press()
  // The system’s question takes the finger away.
  presses.release()
  expect(doing()).toBe('rest')
  await settle()
  expect(ask).toHaveBeenCalledOnce()
  expect(doing()).toBe('listening')
  presses.press()
  presses.release()
  await settle()
  expect(said).toEqual(['Load them.'])
  presses.press()
  expect(doing()).toBe('listening')
  expect(ask).toHaveBeenCalledOnce()
})

it('listens to nothing where the user says no, and says so until that is changed', async () => {
  const { presses, ask, doing } = open()
  ask.mockResolvedValue(false)
  presses.press()
  await settle()
  expect(doing()).toBe('rest')
  expect(presses.refused.get()).toBe(true)
  presses.allowed(true)
  expect(presses.refused.get()).toBe(false)
  presses.press()
  expect(doing()).toBe('listening')
})

it('does not listen once a yes comes too late', async () => {
  for (const goesOn of [
    ({ presses }) => presses.press(),
    ({ presses }) => presses.toggle(),
    ({ presses }) => presses.away(),
    ({ presses }) => presses.leave(),
    ({ now }) => (now.connection = 2)
  ] satisfies ((world: ReturnType<typeof open>) => unknown)[]) {
    const world = open()
    const { presses, ask, doing } = world
    presses.press()
    presses.release()
    goesOn(world)
    presses.release()
    await settle()
    expect(ask).toHaveBeenCalledOnce()
    expect(doing()).toBe('rest')
    // The next press need not ask.
    presses.press()
    expect(doing()).toBe('listening')
    expect(ask).toHaveBeenCalledOnce()
  }
})

it('offers dictation where it is off, and asks for no microphone', () => {
  const { presses, ask, onOffer } = open({ kind: 'off' })
  presses.press()
  // The sheet comes once the finger is up.
  expect(onOffer).not.toHaveBeenCalled()
  presses.release()
  expect(onOffer).toHaveBeenCalledOnce()
  presses.toggle()
  expect(onOffer).toHaveBeenCalledTimes(2)
  expect(ask).not.toHaveBeenCalled()
})

it('asks for no microphone while the model is still downloaded', () => {
  const { presses, ask, doing } = open({ kind: 'downloading' })
  presses.press()
  presses.release()
  expect(ask).not.toHaveBeenCalled()
  expect(doing()).toBe('rest')
})
