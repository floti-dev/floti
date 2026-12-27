import type { Input, WebContents } from 'electron'
import { isModifierPress, panelKeyOf } from '@floti/core/types'
import { panelCommand, staysOn, type PanelKeysState } from '../shared/panelKeys'

/**
 * The panels' key (`panelKey`, Ctrl+Space unless it is changed) and the keys
 * after it, taken in main before anything that has the keyboard sees them: a
 * terminal, a web page, and a plugin's or an artifact's frame alike. The
 * keyboard stays where it is meanwhile.
 *
 * Pressed twice, the second press is let through as it came, so the program
 * under it gets the key itself. Any other key is Floti's: one it does not
 * know only ends it.
 */
export interface PanelKeys {
  /** Reads a key on its way to `contents`. True when it was taken and is nobody else's. */
  press(contents: WebContents, event: { preventDefault: () => void }, input: Input): boolean
  /** Whether the window has a panel for the keys to act on. While it has none, the panels' key is the program's. */
  usable(isUsable: boolean): void
  /** Ends what is on: somebody pressed the mouse in the window, which says itself whether that gives up a new key. */
  pressed(): void
  /** Ends what is on and gives up a new key: somebody left the window or went to a page. */
  leave(): void
  /** The next key pressed, as the setting writes it, or null once it is given up. */
  record(): Promise<string | null>
}

export interface PanelKeysDeps {
  /** The key, read at every press, so that a change holds at once. */
  panelKey: () => string
  /** Floti's window, or null while there is none. */
  window: () => WebContents | null
  tell: (state: PanelKeysState) => void
}

export function createPanelKeys({ panelKey, window, tell }: PanelKeysDeps): PanelKeys {
  let on = false
  let hasPanel = false
  let recording: ((key: string | null) => void) | null = null
  /** The key taken last: held down, it repeats, and none of that is for the program either. */
  let taken: string | null = null

  const recorded = (key: string | null): void => {
    recording?.(key)
    recording = null
  }

  const end = (): void => {
    if (!on) return
    on = false
    tell({ on, command: null })
  }

  return {
    press(contents, event, input) {
      if (input.type !== 'keyDown' || isModifierPress(input)) return false
      const take = (): true => {
        event.preventDefault()
        taken = input.code
        return true
      }
      const isHeld = input.isAutoRepeat && input.code === taken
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
        if (!isPanels || !hasPanel || input.isAutoRepeat) return false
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
      // The window gives the keyboard to the panel it lands in, which a page of its own would keep.
      const own = window()
      if (command !== null && command.do !== 'restore' && own !== null && own !== contents) own.focus()
      tell({ on, command })
      return take()
    },

    usable(isUsable) {
      hasPanel = isUsable
      if (!isUsable) end()
    },

    pressed: end,

    leave() {
      recorded(null)
      end()
    },

    record() {
      this.leave()
      return new Promise((resolve) => {
        recording = resolve
      })
    }
  }
}
