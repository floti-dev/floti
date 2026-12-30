import { afterEach, expect, it, vi } from 'vitest'
import { Cell } from '@floti/core/chat'
import type { SpeechKeyNow } from '../../../../shared/speechKey'
import type { SpeechState } from '../../../../shared/host/protocol'
import { bridge } from '../bridge.testkit'
import { followTalkKey } from './talkKey'
import { Talking } from './talking'

const READY: SpeechState = { speech: { standing: { kind: 'ready' }, bytes: 1, here: 1 }, cleanup: null }

let stop: () => void = () => undefined
afterEach(() => {
  stop()
  bridge.reset()
  document.body.innerHTML = ''
})

function world() {
  const state = new Cell<SpeechState | null>(READY)
  const talking = new Talking({
    speech: { state, turnOn: () => Promise.resolve(), turnOff: () => Promise.resolve(), begin: () => ({ sound: () => Promise.resolve(), finish: () => Promise.resolve('Yes.'), cancel: vi.fn() }) },
    microphone: () => null,
    open: () => Promise.resolve({ close: () => Promise.resolve() }),
    lost: () => undefined,
    copy: () => Promise.resolve(true),
    now: () => 0,
    after: () => () => undefined
  })
  const box = document.body.appendChild(document.createElement('textarea'))
  const other = document.body.appendChild(document.createElement('input'))
  stop = followTalkKey(bridge, talking, state)
  talking.add('chat', { element: () => box, mark: () => null, say: () => null, focus: () => box.focus() })
  const told = async (): Promise<SpeechKeyNow> => {
    await Promise.resolve()
    return bridge.sent('speechKey:now').at(-1) as SpeechKeyNow
  }
  return { state, talking, box, other, told }
}

it('tells main that the key is Floti’s only while a message box or a terminal has the keyboard', async () => {
  const { state, box, other, told } = world()
  expect(await told()).toEqual({ takesKey: [], isOn: false })
  box.focus()
  expect(await told()).toEqual({ takesKey: [null], isOn: false })
  other.focus()
  expect(await told()).toEqual({ takesKey: [], isOn: false })
  box.focus()
  state.set({ ...READY, speech: { ...READY.speech, standing: { kind: 'off' } } })
  expect(await told()).toEqual({ takesKey: [], isOn: false })
})

it('listens as main says the key does, and has it end from anywhere', async () => {
  const { talking, box, other, told } = world()
  box.focus()
  bridge.emit('speechKey:did', { did: 'down' })
  expect(await told()).toEqual({ takesKey: [null], isOn: true })
  bridge.emit('speechKey:did', { did: 'up' })
  expect(talking.now.get()).toMatchObject({ place: 'chat', doing: 'listening' })
  other.focus()
  expect(await told()).toEqual({ takesKey: [null], isOn: true })
  bridge.emit('speechKey:did', { did: 'escape' })
  expect(await told()).toEqual({ takesKey: [], isOn: false })
})

it('gives up what the key began when another key or another window took over', () => {
  const { talking, box } = world()
  box.focus()
  for (const did of ['other', 'left'] as const) {
    bridge.emit('speechKey:did', { did: 'down' })
    expect(talking.isOn).toBe(true)
    bridge.emit('speechKey:did', { did })
    expect(talking.isOn).toBe(false)
  }
})

it('has what is said written down as its window is hidden, or the computer is left', () => {
  const { talking, box } = world()
  box.focus()
  talking.toggle('chat')
  bridge.emit('speechKey:did', { did: 'hidden', window: 'panel-1' })
  expect(talking.now.get().doing).toBe('listening')
  bridge.emit('speechKey:did', { did: 'hidden' })
  expect(talking.now.get().doing).toBe('writing')
  talking.discard()
  talking.toggle('chat')
  bridge.emit('speechKey:did', { did: 'away' })
  expect(talking.now.get().doing).toBe('writing')
})
