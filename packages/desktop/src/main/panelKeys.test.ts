import { describe, expect, it } from 'vitest'
import type { Input, WebContents } from 'electron'
import type { PanelKeysState } from '../shared/panelKeys'
import { createPanelKeys } from './panelKeys'

function world() {
  const state = { key: 'Ctrl+Space', focused: 0 }
  const told: PanelKeysState[] = []
  const window = { focus: () => (state.focused += 1) } as unknown as WebContents
  const page = {} as WebContents
  const apart = {} as WebContents
  const did: string[] = []
  const keys = createPanelKeys({
    panelKey: () => state.key,
    window: () => window,
    panelWindow: (contents) => (contents === apart ? 'apart' : null),
    zoom: (name) => did.push(`zoom ${name}`),
    goHome: () => did.push('home'),
    tell: (each) => told.push(each)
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
  return { state, told, did, keys, press, prefix, page, apart }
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
    keys.usable({ isUsable: false })
    expect([prefix(), prefix()]).toEqual([true, true])
    expect(told).toEqual([])
    keys.usable({ isUsable: true })
    expect(prefix()).toBe(false)
    keys.usable({ isUsable: false })
    expect(told.at(-1)).toEqual({ on: false, command: null })
    expect(press('ArrowLeft')).toBe(true)
  })

  it('is known by its place on the keyboard under an input method', () => {
    const { press } = world()
    expect(press('Space', { key: 'Process', control: true })).toBe(false)
    expect(press('KeyZ', { key: 'Process' })).toBe(false)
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
    keys.leave()
    await expect(again).resolves.toBeNull()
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
    keys.usable({ isUsable: false, window: 'apart' })
    expect(told.at(-1)).toEqual({ on: false, command: null, window: 'apart' })
    expect(prefix({}, apart)).toBe(true)
  })
})
