import type { Input, WebContents } from 'electron'
import { isModifierPress, panelKeyOf, placeOf } from '@floti/core/types'
import { panelCommand, staysOn, type PanelKeysState, type PanelKeysUsable } from '../shared/panelKeys'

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
 * Each time the keys are given up with nothing done, the log says why and never
 * which key it was.
 */
export interface PanelKeys {
  /** Reads a key on its way to `contents`. True when it was taken and is nobody else's. */
  press(contents: WebContents, event: { preventDefault: () => void }, input: Input): boolean
  /** Whether the window has a panel for the keys to act on. While it has none, the panels' key is the program's. */
  usable(usable: PanelKeysUsable): void
  /** Ends what is on: somebody pressed the mouse in the window, which says itself whether that gives up a new key. */
  pressed(): void
  /** Ends what is on and gives up a new key: somebody left the window or went to a page. */
  leave(why: string): void
  /** The next key pressed, as the setting writes it, or null once it is given up. */
  record(): Promise<string | null>
}

export interface PanelKeysDeps {
  /** The key, read at every press, so that a change holds at once. */
  panelKey: () => string
  /** Floti's window, or null while there is none. */
  window: () => WebContents | null
  tell: (state: PanelKeysState) => void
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

export function createPanelKeys({ panelKey, window, tell, log, now = Date.now }: PanelKeysDeps): PanelKeys {
  let on = false
  /** Why there is nothing to act on, or null while there is something. */
  let whyNot: string | null = 'the window has not said what is in focus'
  let recording: ((key: string | null) => void) | null = null
  /** The key taken last: held down, it repeats, and none of that is for the program either. */
  let taken: string | null = null
  /** The key that is down, as far as main has seen. */
  let down: { code: string; at: number } | null = null
  /** Every key seen going down in the window and not let go since. */
  const held = new Set<string>()

  const recorded = (key: string | null): void => {
    recording?.(key)
    recording = null
  }

  const givenUp = (why: string): void => log(`panels' key: given up, as ${why}`)

  const end = (why: string): void => {
    if (!on) return
    on = false
    givenUp(why)
    tell({ on, command: null })
  }

  return {
    press(contents, event, pressedKey) {
      const input = { ...pressedKey, code: placeOf(pressedKey) }
      if (input.type === 'keyUp' && input.code === down?.code) down = null
      if (input.type === 'keyDown') held.add(input.code)
      else if (!held.delete(input.code) && held.size > 0 && panelKeyOf(input) === panelKey()) {
        log("panels' key: let go, but its press never reached Floti; another program may have taken it")
      }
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
        if (!isHeld && input.code === 'Escape') recorded(null)
        else if (!isHeld) recorded(pressed)
        return take()
      }
      const isPanels = pressed === panelKey()
      if (!on) {
        if (isHeld) return take()
        taken = null
        if (isRepeat) return false
        if (!isPanels) {
          const isAlmost = panelKeyOf({ ...input, alt: false, meta: false }) === panelKey()
          if (isAlmost) givenUp('Alt or the Windows key is down too')
          return false
        }
        if (whyNot !== null) {
          givenUp(whyNot)
          // The window answers with what it has now, so nothing it said and main missed keeps the key off.
          tell({ on, command: null })
          return false
        }
        on = true
        tell({ on, command: null })
        return take()
      }
      if (isPanels) {
        if (isHeld) return take()
        on = false
        taken = null
        tell({ on, command: null })
        return false
      }
      const command = panelCommand(input)
      if (isHeld && !staysOn(command)) return take()
      on = staysOn(command)
      if (command === null) givenUp('the next key is none of the panels’')
      // The window gives the keyboard to the panel it lands in, which a page of its own would keep.
      const own = window()
      if (command !== null && command.do !== 'restore' && own !== null && own !== contents) own.focus()
      tell({ on, command })
      return take()
    },

    usable({ isUsable, why = 'no-panel' }) {
      whyNot = isUsable ? null : WHY_NOT[why]
      if (whyNot !== null) end(whyNot)
    },

    pressed: () => end('the mouse was pressed'),

    leave(why) {
      held.clear()
      recorded(null)
      end(why)
    },

    record() {
      this.leave('a new key is asked for')
      return new Promise((resolve) => {
        recording = resolve
      })
    }
  }
}
