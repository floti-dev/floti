import { describe, expect, it } from 'vitest'
import type { Input, WebContents } from 'electron'
import type { PanelKeyHeard, PanelKeysState } from '../shared/panelKeys'
import { createPanelKeys } from './panelKeys'

function world() {
  const state = { key: 'Ctrl+Space', focused: 0, now: 0 }
  const told: PanelKeysState[] = []
  const heard: PanelKeyHeard[] = []
  const logged: string[] = []
  const window = { focus: () => (state.focused += 1) } as unknown as WebContents
  const page = {} as WebContents
  const apart = {} as WebContents
  const did: string[] = []
  const keys = createPanelKeys({
    panelKey: () => state.key,
    sessionKeys: () => ({ next: 'Ctrl+Shift+ArrowDown', previous: 'Ctrl+Shift+ArrowUp' }),
    speechKey: () => 'F8',
    window: () => window,
    panelWindow: (contents) => (contents === apart ? 'apart' : null),
    zoom: (name) => did.push(`zoom ${name}`),
    goHome: () => did.push('home'),
    tell: (each) => told.push(each),
    hear: (each) => heard.push(each),
    log: (line) => logged.push(line),
    now: () => state.now
  })
  keys.usable({ isUsable: true })
  /** Presses a key, and says whether the program under it got it. */
  const press = (code: string, more: Partial<Input> = {}, at = window): boolean => {
    let reached = true
    const input = { type: 'keyDown', key: code, code, control: false, shift: false, alt: false, meta: false, isAutoRepeat: false, ...more }
    const took = keys.press(at, { preventDefault: () => (reached = false) }, input as Input)
    expect(took).toBe(!reached)
    return reached
  }
  const prefix = (more: Partial<Input> = {}, at = window): boolean => press('Space', { control: true, ...more }, at)
  return { state, told, heard, logged, did, keys, press, prefix, page, apart }
}

const go = { do: 'go', edge: 'left' }

describe('the panels’ key', () => {
  it('is taken, and the key after it says what to do', () => {
    const { told, press, prefix } = world()
    expect(prefix()).toBe(false)
    expect(press('ArrowLeft')).toBe(false)
    expect(told).toEqual([{ on: true, command: null }, { on: false, command: go }])
    expect(press('ArrowLeft')).toBe(true)
  })

  it('goes to the program when it is pressed twice, and then starts anew', () => {
    const { told, prefix } = world()
    expect([prefix(), prefix(), prefix()]).toEqual([false, true, false])
    expect(told.map(({ on }) => on)).toEqual([true, false, true])
  })

  it('goes to the program each time while the window has no panel to act on, and ends when it no longer has', () => {
    const { told, keys, press, prefix } = world()
    keys.usable({ isUsable: false, why: 'overlay' })
    expect([prefix(), prefix()]).toEqual([true, true])
    // Each asks the window again.
    expect(told).toEqual([{ on: false, command: null }, { on: false, command: null }])
    keys.usable({ isUsable: true })
    expect(prefix()).toBe(false)
    keys.usable({ isUsable: false, why: 'overlay' })
    expect(told.at(-1)).toEqual({ on: false, command: null })
    expect(press('ArrowLeft')).toBe(true)
  })

  it('is known by its place on the keyboard under an input method', () => {
    const { press } = world()
    expect(press('Space', { key: 'Process', control: true })).toBe(false)
    expect(press('KeyZ', { key: 'Process' })).toBe(false)
  })

  it('is known, as the keys after it are, when a program passes them on without their place', () => {
    const { told, press } = world()
    const sent = { code: '', control: true }
    expect(press('', { ...sent, key: 'Control' })).toBe(true)
    expect(press('', { ...sent, key: ' ' })).toBe(false)
    expect(press('', { ...sent, key: ' ', isAutoRepeat: true })).toBe(false)
    // What some send to hide a modifier is no key.
    expect(press('', { ...sent, key: 'Unidentified' })).toBe(true)
    expect(press('', { ...sent, key: 'Control', isAutoRepeat: true })).toBe(true)
    expect(press('', { ...sent, key: 'v' })).toBe(false)
    expect(told).toEqual([{ on: true, command: null }, { on: false, command: { do: 'split', edge: 'right' } }])
  })

  it('says in the log why it was given up, and not which key it was', () => {
    const { logged, keys, press, prefix } = world()
    prefix()
    press('KeyV')
    prefix()
    press('Escape')
    prefix()
    prefix()
    expect(logged).toEqual([])
    prefix()
    keys.pressed()
    prefix()
    keys.leave('the window lost the keyboard')
    prefix()
    press('KeyQ')
    for (const why of ['page', 'overlay', 'no-panel'] as const) {
      keys.usable({ isUsable: false, why })
      prefix()
      press('KeyQ')
    }
    expect(logged).toEqual(
      [
        'the mouse was pressed',
        'the window lost the keyboard',
        'the next key is none of the panels’',
        'a page is over the panels',
        'a dialog or a menu is open',
        'no panel is in focus'
      ].map((why) => `panels' key: given up, as ${why}`)
    )
  })

  it('is a new press, though Windows calls it a repeat, when its last release was lost', () => {
    const { state, told, press, prefix } = world()
    expect([prefix(), prefix()]).toEqual([false, true])
    // Held on, it stays the program's.
    expect(prefix({ isAutoRepeat: true })).toBe(true)
    state.now = 5000
    expect(prefix({ isAutoRepeat: true })).toBe(false)
    press('Space', { type: 'keyUp' })
    expect(prefix({ isAutoRepeat: true })).toBe(true)
    expect(told.map(({ on }) => on)).toEqual([true, false, true, false])
  })

  it('says in the log that it was let go and never pressed, as when another program takes the press', () => {
    const { logged, told, keys, press, prefix } = world()
    const up = { type: 'keyUp' as const }
    press('ControlLeft', { control: true })
    prefix(up)
    expect(logged).toEqual(["panels' key: let go, but its press never reached Floti; another program may have taken it"])
    expect(told).toEqual([])
    // Pressed here, with the next key before it is let go.
    prefix()
    press('KeyV', { control: true })
    prefix(up)
    // Pressed in the window the user came from.
    keys.leave('the window lost the keyboard')
    prefix(up)
    expect(logged).toHaveLength(1)
  })

  it('says in the log that another modifier was down with it', () => {
    const { logged, prefix } = world()
    expect(prefix({ meta: true })).toBe(true)
    expect(prefix({ shift: true })).toBe(true)
    expect(logged).toEqual(["panels' key: given up, as Alt or the Windows key is down too"])
  })

  it('keeps on through moving and sizing, until Escape', () => {
    const { told, press, prefix } = world()
    prefix()
    press('ArrowUp', { shift: true })
    press('ArrowUp', { shift: true, isAutoRepeat: true })
    press('ArrowRight', { alt: true })
    expect(press('Escape')).toBe(false)
    expect(told.slice(1)).toEqual([
      { on: true, command: { do: 'move', edge: 'top' } },
      { on: true, command: { do: 'move', edge: 'top' } },
      { on: true, command: { do: 'size', edge: 'right' } },
      { on: false, command: { do: 'restore' } }
    ])
  })

  it('minimizes with M, and the others with Shift+M', () => {
    const { told, press, prefix } = world()
    for (const held of [{}, { shift: true }, { alt: true }]) {
      prefix()
      press('KeyM', held)
    }
    expect(told.filter(({ on }) => !on).map(({ command }) => command)).toEqual([{ do: 'minimize' }, { do: 'minimizeOthers' }, null])
  })

  it('lets nothing of a held key through, nor does what it says again', () => {
    const { told, press, prefix } = world()
    prefix()
    expect(prefix({ isAutoRepeat: true })).toBe(false)
    expect(press('KeyX', { control: true })).toBe(false)
    expect(press('KeyX', { isAutoRepeat: true })).toBe(false)
    expect(told).toEqual([{ on: true, command: null }, { on: false, command: { do: 'close' } }])
    expect(press('KeyX')).toBe(true)
  })

  it('ends with a key it does not know, which types nothing, and not with a modifier', () => {
    const { told, press, prefix } = world()
    prefix()
    expect(press('ShiftLeft', { shift: true })).toBe(true)
    expect(told).toHaveLength(1)
    expect(press('KeyQ')).toBe(false)
    expect(told.at(-1)).toEqual({ on: false, command: null })
  })

  it('takes the keyboard from a web page only for a key that does something', () => {
    const { state, press, prefix, page } = world()
    prefix({}, page)
    press('Escape', {}, page)
    prefix({}, page)
    expect(state.focused).toBe(0)
    press('ArrowLeft', {}, page)
    expect(state.focused).toBe(1)
  })

  it('is another key at once when the setting changes', () => {
    const { state, press, prefix } = world()
    state.key = 'Alt+Backquote'
    expect(prefix()).toBe(true)
    expect(press('Backquote', { alt: true })).toBe(false)
  })

  it('is recorded from the next key, which does nothing else', async () => {
    const { told, keys, press, prefix } = world()
    const key = keys.record()
    expect(press('ControlLeft', { control: true })).toBe(true)
    expect(press('KeyB', { control: true })).toBe(false)
    await expect(key).resolves.toBe('Ctrl+KeyB')
    const same = keys.record()
    prefix()
    await expect(same).resolves.toBe('Ctrl+Space')
    expect(told).toEqual([])
  })

  it('is waited for past a key that cannot be it, saying which and what is down', async () => {
    const { heard, keys, press } = world()
    const key = keys.record()
    press('ControlLeft', { control: true })
    expect(press('KeyV', { control: true })).toBe(false)
    press('ControlLeft', { type: 'keyUp' })
    // Sent by a program to hide a modifier.
    press('', { key: 'Unidentified', alt: true })
    expect(heard).toEqual([
      { held: 'Ctrl+', refused: null },
      { held: 'Ctrl+', refused: null },
      { held: 'Ctrl+', refused: 'Ctrl+KeyV' },
      { held: '', refused: null },
      { held: 'Alt+', refused: null }
    ])
    press('KeyB', { control: true })
    await expect(key).resolves.toBe('Ctrl+KeyB')
    press('ControlLeft', { control: true })
    expect(heard).toHaveLength(6)
  })

  it('has its own presses and those with no code in the log while a new one is asked for, and no other', () => {
    const { logged, keys, press, prefix } = world()
    void keys.record()
    press('KeyQ', { key: 'q' })
    press('ControlLeft', { control: true })
    press('', { key: 'q' })
    press('', { key: 'Unidentified', control: true, alt: true })
    press('', { key: 'Unidentified', control: true, alt: true })
    prefix({ key: ' ' })
    prefix({ key: ' ', type: 'keyUp' })
    expect(logged.filter((line) => line.includes('for a new one')).map((line) => line.replace(/.*: /, ''))).toEqual([
      'keyDown, another place, no code, one character, no modifiers',
      'keyDown, another place, no code, no character, Ctrl+Alt+',
      "keyDown, the panels' key's place, a code, one character, Ctrl+"
    ])
  })

  it('is not recorded when that is given up, which a press of the mouse alone does not do', async () => {
    const { keys, press, prefix } = world()
    const escaped = keys.record()
    press('Escape')
    await expect(escaped).resolves.toBeNull()
    const pressed = keys.record()
    keys.pressed()
    prefix()
    await expect(pressed).resolves.toBe('Ctrl+Space')
    const left = keys.record()
    const again = keys.record()
    await expect(left).resolves.toBeNull()
    keys.leave('it was')
    await expect(again).resolves.toBeNull()
  })
})

describe('the switcher and the session keys', () => {
  const cycle = { control: true, shift: true }

  it.each(['page', 'no-panel'] as const)('need no panel (%s), where the other keys do nothing', (why) => {
    const { told, keys, press, prefix } = world()
    keys.usable({ isUsable: false, why })
    expect(prefix()).toBe(false)
    expect(press('KeyV')).toBe(false)
    expect(told.at(-1)).toEqual({ on: false, command: null })
    prefix()
    // Said again, as the window does when the keys end.
    keys.usable({ isUsable: false, why })
    expect(press('KeyS')).toBe(false)
    expect(told.at(-1)).toEqual({ on: false, command: { do: 'switch' } })
    expect(press('ArrowDown', cycle)).toBe(false)
    expect(told.at(-1)).toEqual({ on: false, command: { do: 'cycle', step: 1 } })
  })

  it('open it once for a key held down, and tell the program nothing of its release', () => {
    const { told, press, prefix } = world()
    prefix()
    expect(press('KeyS')).toBe(false)
    expect(press('KeyS', { isAutoRepeat: true })).toBe(false)
    expect(press('KeyS', { type: 'keyUp' })).toBe(false)
    expect(told.filter(({ command }) => command?.do === 'switch')).toHaveLength(1)
    expect(press('KeyS')).toBe(true)
    expect(press('KeyS', { type: 'keyUp' })).toBe(true)
  })

  it('go on for as long as one is held, taking the keyboard from a web page', () => {
    const { state, told, press, page } = world()
    press('ArrowUp', cycle, page)
    press('ArrowUp', { ...cycle, isAutoRepeat: true }, page)
    expect(told.map(({ command }) => command)).toEqual([{ do: 'cycle', step: -1 }, { do: 'cycle', step: -1 }])
    expect(state.focused).toBe(2)
  })

  it('are the program’s under a dialog or a menu', () => {
    const { told, keys, press } = world()
    keys.usable({ isUsable: false, why: 'overlay' })
    expect(press('ArrowDown', cycle)).toBe(true)
    expect(told).toEqual([])
  })

  it('come to Floti’s window from a panel’s own, which is named', () => {
    const { told, did, press, prefix, apart } = world()
    prefix({}, apart)
    expect(press('KeyS', {}, apart)).toBe(false)
    expect(told.slice(1)).toEqual([
      { on: false, command: null, window: 'apart' },
      { on: false, command: { do: 'switch' }, from: 'apart' }
    ])
    press('ArrowDown', cycle, apart)
    expect(told.at(-1)).toEqual({ on: false, command: { do: 'cycle', step: 1 }, from: 'apart' })
    expect(did).toEqual(['home', 'home'])
  })

  it('are recorded with an arrow, which the panels’ key cannot be', async () => {
    const { heard, keys, press } = world()
    const key = keys.record('session')
    press('ArrowDown', { alt: true })
    await expect(key).resolves.toBe('Alt+ArrowDown')
    void keys.record()
    press('ArrowDown', { alt: true })
    expect(heard.at(-1)?.refused).toBe('Alt+ArrowDown')
  })

  it('can be a modifier alone for the key to talk, and never another of Floti’s keys', async () => {
    const { heard, keys, press } = world()
    const up = (code: string): boolean => press(code, { type: 'keyUp' })
    const key = keys.record('speech')
    expect(keys.isRecording()).toBe(true)
    // One with another key is that shortcut, and the panels' key is taken.
    press('ControlRight', { control: true })
    press('Space', { control: true })
    expect(heard.at(-1)).toEqual({ held: 'Ctrl+', refused: 'Ctrl+Space' })
    up('Space')
    up('ControlRight')
    press('ShiftLeft', { shift: true })
    up('ShiftLeft')
    press('ShiftRight', { shift: true })
    up('ShiftRight')
    await expect(key).resolves.toBe('ShiftRight')
    expect(keys.isRecording()).toBe(false)

    const panel = keys.record('panel')
    press('F8')
    expect(heard.at(-1)).toEqual({ held: '', refused: 'F8' })
    press('ControlRight', { control: true })
    up('ControlRight')
    press('F9')
    await expect(panel).resolves.toBe('F9')
  })
})

describe('the panels’ key in a panel’s own window', () => {
  it.each([
    ['KeyF', { do: 'float' }],
    ['KeyX', { do: 'close' }]
  ])('puts the panel back with %s', (code, command) => {
    const { told, press, prefix, apart } = world()
    prefix({}, apart)
    expect(press(code, {}, apart)).toBe(false)
    expect(told).toEqual([
      { on: true, command: null, window: 'apart' },
      { on: false, command: null, window: 'apart' },
      { on: false, command, window: 'apart' }
    ])
  })

  it('zooms the window, goes to Floti’s with an arrow, and does nothing else', () => {
    const { told, did, press, prefix, apart } = world()
    for (const code of ['KeyZ', 'ArrowLeft', 'KeyV', 'Escape']) {
      prefix({}, apart)
      expect(press(code, {}, apart)).toBe(false)
    }
    expect(did).toEqual(['zoom apart', 'home'])
    expect(told.every(({ command }) => command === null)).toBe(true)
    expect(told.at(-1)).toMatchObject({ on: false })
  })

  it('is each window’s own: one goes on in no other, and only what covers the panel there gives the key up', () => {
    const { told, keys, press, prefix, apart } = world()
    prefix()
    expect(press('KeyX', {}, apart)).toBe(true)
    expect(told).toEqual([{ on: true, command: null }, { on: false, command: null }])
    keys.usable({ isUsable: false })
    expect(prefix({}, apart)).toBe(false)
    keys.usable({ isUsable: false, why: 'overlay', window: 'apart' })
    expect(told.at(-1)).toEqual({ on: false, command: null, window: 'apart' })
    expect(prefix({}, apart)).toBe(true)
  })
})
