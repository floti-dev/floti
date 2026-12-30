import type { Input, WebContents } from 'electron'
import { isModifierPress, isPanelKey, isSessionKey, isSpeechKey, panelKeyOf, placeOf } from '@floti/core/types'
import { panelCommand, staysOn, type KeyKind, type PanelCommand, type PanelKeyHeard, type PanelKeysState, type PanelKeysUsable } from '../shared/panelKeys'

/**
 * The panels' key (`panelKey`, Ctrl+Space unless it is changed) and the keys
 * after it, taken in main before anything that has the keyboard sees them: a
 * terminal, a web page, and a plugin's or an artifact's frame alike. The
 * keyboard stays where it is meanwhile.
 *
 * Pressed twice, the second press is let through as it came, so the program
 * under it gets the key itself. Any other key is Floti's: one it does not
 * know only ends it.
 *
 * In a panel's own window there is one panel, and no place for another: F and
 * X put it back, Z fills the screen, an arrow goes to Floti's window, and the
 * others do nothing.
 *
 * S, for the switcher, and the two keys that go to the next session and the
 * one before (`nextSessionKey`, `previousSessionKey`), which follow no other,
 * need no panel: only a dialog or a menu keeps them from the window. Pressed in
 * a panel's own window, Floti's comes to the front and does them.
 *
 * Each time the keys are given up with nothing done, the log says why and never
 * which key it was. While a new key is asked for, it has the shape of a press of
 * the panels' key and of one that does not say which key it is, and of no other.
 */
export interface PanelKeys {
  /** Reads a key on its way to `contents`. True when it was taken and is nobody else's. */
  press(contents: WebContents, event: { preventDefault: () => void }, input: Input): boolean
  /** Whether a window has a panel for the keys to act on. While it has none they do only what needs none, and under a dialog or a menu they are the program's. */
  usable(usable: PanelKeysUsable): void
  /** Ends what is on: somebody pressed the mouse in the window, which says itself whether that gives up a new key. */
  pressed(): void
  /** Ends what is on and gives up a new key: somebody left the window or went to a page. */
  leave(why: string): void
  /** The next key pressed that can be one of `kind` and is no other of Floti's, as the setting writes it, or null once it is given up. */
  record(kind?: KeyKind): Promise<string | null>
  /** Whether a new key is asked for. */
  isRecording(): boolean
}

export interface PanelKeysDeps {
  /** The key, read at every press, so that a change holds at once. */
  panelKey: () => string
  /** The keys that go to the next session and the one before, read as that one is. */
  sessionKeys: () => { next: string; previous: string }
  /** The key that is held to talk, read as they are. */
  speechKey: () => string
  /** Floti's window, or null while there is none. */
  window: () => WebContents | null
  /** The panel window that `contents` are in, by its name, or null for Floti's. */
  panelWindow: (contents: WebContents) => string | null
  /** Fills the screen with a panel window, or gives it its size back. */
  zoom: (name: string) => void
  /** Brings Floti's window to the front. */
  goHome: () => void
  tell: (state: PanelKeysState) => void
  /** What is pressed while a new key is asked for. */
  hear: (heard: PanelKeyHeard) => void
  log: (line: string) => void
  now?: () => number
}

/** How long after the last one a repeat of a held key can come: the longest wait Windows can be set to is a second. */
const REPEATS_WITHIN_MS = 1500

const WHY_NOT: Readonly<Record<NonNullable<PanelKeysUsable['why']>, string>> = {
  page: 'a page is over the panels',
  overlay: 'a dialog or a menu is open',
  'no-panel': 'no panel is in focus'
}

/** Why there is no panel to act on in a window, and whether it takes no key at all. */
interface WhyNot {
  why: string
  isClosed: boolean
}

export function createPanelKeys({ panelKey, sessionKeys, speechKey, window, panelWindow, zoom, goHome, tell, hear, log, now = Date.now }: PanelKeysDeps): PanelKeys {
  /** The window the next key is the panels' in: a panel window's name, null for Floti's, or false while it is not. */
  let on: string | null | false = false
  /** Why there is nothing to act on in a window, by its name, null for Floti's. One with something is not in it. */
  const whyNot = new Map<string | null, WhyNot>([[null, { why: 'the window has not said what is in focus', isClosed: true }]])
  let recording: { answer: (key: string | null) => void; isKey: (key: string) => boolean } | null = null
  /** The modifier that went down alone while a new key is asked for: let go with nothing else pressed, it is a key too. */
  let lone: string | null = null
  /** The key taken last: held down, it repeats, and none of that is for the program either. */
  let taken: string | null = null
  /** The key that is down, as far as main has seen. */
  let down: { code: string; at: number } | null = null
  /** Every key seen going down in the window and not let go since. */
  const held = new Set<string>()

  /** The shape of the press logged last for a new key: one held down is logged once. */
  let shape = ''

  /** Logs what a press for a new key looks like, and nothing of which key it is but that it is the panels'. */
  const logShape = (raw: Input, place: string): void => {
    const isPanels = place !== '' && place === panelKey().split('+').at(-1)
    if (raw.code !== '' && !isPanels) return
    const now = [
      raw.type,
      isPanels ? "the panels' key's place" : 'another place',
      raw.code === '' ? 'no code' : 'a code',
      raw.key.length === 1 ? 'one character' : 'no character',
      panelKeyOf({ ...raw, code: '' }) || 'no modifiers'
    ].join(', ')
    if (now !== shape) log(`panels' key: heard for a new one: ${now}`)
    shape = now
  }

  const recorded = (key: string | null): void => {
    recording?.answer(key)
    recording = null
    lone = null
  }

  const givenUp = (why: string): void => log(`panels' key: given up, as ${why}`)

  /** Whether a key can be the new one of `kind`. */
  const canBe: Readonly<Record<KeyKind, (key: string) => boolean>> = {
    panel: (key) => isPanelKey(key) && key !== speechKey(),
    session: (key) => isSessionKey(key) && key !== speechKey(),
    speech: (key) => isSpeechKey(key) && ![panelKey(), ...Object.values(sessionKeys())].includes(key)
  }

  const say = (at: string | null, isOn: boolean, command: PanelKeysState['command'] = null): void =>
    tell({ on: isOn, command, ...(at === null ? {} : { window: at }) })

  /** Ends what is on, and says why in the log where nothing was done. */
  const end = (why: string | null): void => {
    if (on === false) return
    const at = on
    on = false
    if (why !== null) givenUp(why)
    say(at, false)
  }

  /** Has Floti's window do what needs no panel, from whichever window it was pressed in. */
  const doAtHome = (command: PanelCommand, at: string | null, contents: WebContents): void => {
    if (at !== null) goHome()
    const own = window()
    if (own !== null && own !== contents) own.focus()
    tell({ on: false, command, ...(at === null ? {} : { from: at }) })
  }

  return {
    press(contents, event, pressedKey) {
      const input = { ...pressedKey, code: placeOf(pressedKey) }
      if (recording !== null) {
        logShape(pressedKey, input.code)
        hear({ held: panelKeyOf({ ...input, code: '' }), refused: null })
      }
      if (input.type === 'keyUp' && input.code === down?.code) down = null
      if (input.type === 'keyDown') held.add(input.code)
      else if (!held.delete(input.code) && held.size > 0 && panelKeyOf(input) === panelKey()) {
        log("panels' key: let go, but its press never reached Floti; another program may have taken it")
      }
      if (recording !== null && input.type === 'keyUp' && input.code === lone) {
        if (recording.isKey(input.code)) recorded(input.code)
        else lone = null
      }
      if (input.type === 'keyUp' && taken !== null && input.code === taken) {
        // What was not told of the press is not told of its release.
        event.preventDefault()
        taken = null
        return true
      }
      if (recording !== null && input.type === 'keyDown') lone = isModifierPress(input) && held.size === 1 ? input.code : null
      if (input.type !== 'keyDown' || isModifierPress(input)) return false
      // Sent by a program and no key of a keyboard's, as some send to hide a modifier.
      if (input.code === '' && input.key.length !== 1) return false
      const take = (): true => {
        event.preventDefault()
        taken = input.code
        return true
      }
      // A program that hooks the keyboard can keep a key's release from Windows, which then calls each new press a repeat.
      const isRepeat = input.isAutoRepeat && input.code === down?.code && now() - down.at < REPEATS_WITHIN_MS
      down = { code: input.code, at: now() }
      const isHeld = isRepeat && input.code === taken
      const pressed = panelKeyOf(input)

      if (recording !== null) {
        if (isHeld) return take()
        if (input.code === 'Escape') recorded(null)
        else if (recording.isKey(pressed)) recorded(pressed)
        else if (input.code !== '') hear({ held: panelKeyOf({ ...input, code: '' }), refused: pressed })
        return take()
      }
      const isPanels = pressed === panelKey()
      const at = panelWindow(contents)
      if (on !== at) end('a key was pressed in another window')
      const nothing = whyNot.get(at)
      if (on === false) {
        const { next, previous } = sessionKeys()
        if (!isPanels && (pressed === next || pressed === previous) && nothing?.isClosed !== true) {
          doAtHome({ do: 'cycle', step: pressed === next ? 1 : -1 }, at, contents)
          return take()
        }
        if (isHeld) return take()
        taken = null
        if (isRepeat) return false
        if (!isPanels) {
          const isAlmost = panelKeyOf({ ...input, alt: false, meta: false }) === panelKey()
          if (isAlmost) givenUp('Alt or the Windows key is down too')
          return false
        }
        if (nothing?.isClosed === true) {
          givenUp(nothing.why)
          // The window answers with what it has now, so nothing it said and main missed keeps the key off.
          say(at, false)
          return false
        }
        on = at
        say(at, true)
        return take()
      }
      if (isPanels) {
        if (isHeld) return take()
        end(null)
        taken = null
        return false
      }
      const command = panelCommand(input)
      if (command?.do === 'switch') {
        end(null)
        doAtHome(command, at, contents)
        return take()
      }
      if (nothing !== undefined) {
        end(command?.do === 'restore' ? null : nothing.why)
        return take()
      }
      if (at !== null) {
        end(command === null ? 'the next key is none of the panels’' : null)
        if (command?.do === 'zoom') zoom(at)
        else if (command?.do === 'go') goHome()
        else if (command?.do === 'float' || command?.do === 'close') say(at, false, command)
        return take()
      }
      if (isHeld && !staysOn(command)) return take()
      on = staysOn(command) ? at : false
      if (command === null) givenUp('the next key is none of the panels’')
      // The window gives the keyboard to the panel it lands in, which a page of its own would keep.
      const own = window()
      if (command !== null && command.do !== 'restore' && own !== null && own !== contents) own.focus()
      say(at, on !== false, command)
      return take()
    },

    usable({ isUsable, why = 'no-panel', window: name = null }) {
      if (isUsable) whyNot.delete(name)
      else {
        const hadPanel = !whyNot.has(name)
        const isClosed = why === 'overlay'
        whyNot.set(name, { why: WHY_NOT[why], isClosed })
        if (on === name && (hadPanel || isClosed)) end(WHY_NOT[why])
      }
    },

    pressed: () => end('the mouse was pressed'),

    leave(why) {
      held.clear()
      recorded(null)
      end(why)
    },

    record(kind = 'panel') {
      this.leave('a new key is asked for')
      shape = ''
      return new Promise((resolve) => {
        recording = { answer: resolve, isKey: canBe[kind] }
      })
    },

    isRecording: () => recording !== null
  }
}
