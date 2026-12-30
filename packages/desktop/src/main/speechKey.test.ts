import { describe, expect, it } from 'vitest'
import type { Input, WebContents } from 'electron'
import type { SpeechKeyTold } from '../shared/speechKey'
import { createSpeechKey } from './speechKey'

function world(key = 'ControlRight') {
  const state = { key, now: 0, recording: false }
  const told: SpeechKeyTold[] = []
  const home = {} as WebContents
  const apart = {} as WebContents
  const speech = createSpeechKey({
    speechKey: () => state.key,
    isTaken: (each) => each === 'Ctrl+Space',
    isRecording: () => state.recording,
    panelWindow: (contents) => (contents === apart ? 'apart' : null),
    tell: (each) => told.push(each),
    now: () => state.now
  })
  speech.now({ takesKey: [null, 'apart'], isOn: false })
  /** Whether the program under it got the key. */
  const send = (type: 'keyDown' | 'keyUp', code: string, more: Partial<Input> = {}, at = home): boolean => {
    let reached = true
    const own = { control: code.startsWith('Control'), shift: code.startsWith('Shift'), alt: code.startsWith('Alt'), meta: code.startsWith('Meta') }
    const input = { type, key: code, code, isAutoRepeat: false, ...(type === 'keyDown' ? own : {}), ...more }
    const took = speech.press(at, { preventDefault: () => (reached = false) }, input as Input)
    expect(took).toBe(!reached)
    return reached
  }
  return {
    state,
    speech,
    apart,
    down: (code: string, more?: Partial<Input>, at?: WebContents) => send('keyDown', code, more, at),
    up: (code: string, more?: Partial<Input>, at?: WebContents) => send('keyUp', code, more, at),
    did: () => told.splice(0).map(({ did, window }) => (window === undefined ? did : `${did} in ${window}`))
  }
}

describe('the key to talk', () => {
  it('goes down once however long it repeats, and up, and the program sees it all', () => {
    const { state, down, up, did } = world()
    expect(down('ControlRight')).toBe(true)
    for (let i = 0; i < 5; i++) {
      state.now += 500
      expect(down('ControlRight', { isAutoRepeat: true })).toBe(true)
    }
    expect(up('ControlRight')).toBe(true)
    expect(did()).toEqual(['down', 'up'])
  })

  it('is a shortcut’s when any other key, the mouse or the wheel comes while it is down', () => {
    const { speech, down, up, did } = world()
    down('ControlRight')
    expect(down('KeyC', { control: true })).toBe(true)
    up('KeyC', { control: true })
    up('ControlRight')
    expect(did()).toEqual(['down', 'other'])
    down('ControlRight')
    expect(down('Space', { control: true })).toBe(true)
    up('ControlRight')
    up('Space')
    expect(did()).toEqual(['down', 'other'])
    down('ControlRight')
    speech.pressed()
    up('ControlRight')
    expect(did()).toEqual(['down', 'other'])
  })

  it('is not the key at the left, nor one pressed with another modifier down', () => {
    const { down, did } = world()
    down('ControlLeft', { control: true })
    down('ControlRight', { shift: true })
    expect(did()).toEqual([])
  })

  it('is no press of it while the one at the left, or any other key, is down', () => {
    const { state, down, up, did } = world()
    down('ControlLeft')
    state.now += 5000
    down('ControlRight')
    up('ControlLeft', { control: true })
    // Still held as the other goes up, it is no press of it either.
    down('ControlRight', { isAutoRepeat: true })
    up('ControlRight')
    down('KeyA')
    down('ControlRight')
    up('ControlRight')
    expect(did()).toEqual([])
    up('KeyA')
    down('ControlRight')
    expect(did()).toEqual(['down'])
  })

  it('counts a key as up when its release was lost, or the window lost the keyboard', () => {
    const { state, speech, down, up, did } = world()
    // Another key says that no Ctrl is down.
    down('ControlLeft')
    down('KeyA')
    up('KeyA')
    down('ControlRight')
    up('ControlRight')
    expect(did()).toEqual(['down', 'up'])
    // Held, it would have repeated by now.
    down('KeyA')
    state.now += 1500
    down('ControlRight')
    up('ControlRight')
    expect(did()).toEqual(['down', 'up'])
    down('ControlLeft')
    speech.leave()
    down('ControlRight')
    expect(did()).toEqual(['down'])
  })

  it('ends with the keyboard leaving its window', () => {
    const { speech, down, up, did, apart } = world()
    down('ControlRight', {}, apart)
    speech.leave()
    up('ControlRight', {}, apart)
    speech.leave()
    expect(did()).toEqual(['down in apart', 'left in apart'])
  })

  it('takes the next press for a release that never came, though Windows calls it a repeat', () => {
    const { state, down, up, did } = world()
    down('ControlRight')
    state.now += 5000
    down('ControlRight', { isAutoRepeat: true })
    up('ControlRight')
    expect(did()).toEqual(['down', 'up'])
  })

  it('does nothing in a window with nowhere to talk, and while a new key is asked for', () => {
    const { state, speech, down, did, apart } = world()
    speech.now({ takesKey: ['apart'], isOn: false })
    down('ControlRight')
    expect(did()).toEqual([])
    state.recording = true
    down('ControlRight', {}, apart)
    expect(did()).toEqual([])
  })

  it('is taken whole when it is a key that does something else, and only where it can talk', () => {
    const { speech, down, up, did } = world('Ctrl+Shift+KeyB')
    const held = { control: true, shift: true }
    expect(down('KeyB', held)).toBe(false)
    expect(down('KeyB', { ...held, isAutoRepeat: true })).toBe(false)
    expect(up('ShiftLeft', { control: true })).toBe(true)
    expect(up('KeyB')).toBe(false)
    expect(did()).toEqual(['down', 'up'])
    speech.now({ takesKey: [], isOn: false })
    expect(down('KeyB', held)).toBe(true)
    expect(did()).toEqual([])
  })

  it('gives way to the panels’ key', () => {
    const { down, did } = world('Ctrl+Space')
    expect(down('Space', { control: true })).toBe(true)
    expect(did()).toEqual([])
  })
})

describe('Escape', () => {
  it('throws away what is listened to, and the program never sees it', () => {
    const { speech, down, up, did } = world()
    speech.now({ takesKey: [null], isOn: true })
    expect(down('Escape')).toBe(false)
    expect(up('Escape')).toBe(false)
    expect(did()).toEqual(['escape'])
  })

  it('is taken while the key is down, before the window has said that it listens', () => {
    const { down, up, did } = world()
    down('ControlRight')
    expect(down('Escape', { control: true })).toBe(false)
    up('ControlRight')
    expect(did()).toEqual(['down', 'escape'])
  })

  it('is the program’s otherwise', () => {
    const { down, did } = world()
    expect(down('Escape')).toBe(true)
    expect(did()).toEqual([])
  })
})
