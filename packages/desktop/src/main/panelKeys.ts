import type { Input, WebContents } from 'electron'
import { isModifierPress, panelKeyOf } from '@floti/core/types'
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
 * In a panel's own window there is one panel, and no place for another: F and
 * X put it back, Z fills the screen, an arrow goes to Floti's window, and the
 * others do nothing.
 */
export interface PanelKeys {
  /** Reads a key on its way to `contents`. True when it was taken and is nobody else's. */
  press(contents: WebContents, event: { preventDefault: () => void }, input: Input): boolean
  /** Whether a window has a panel for the keys to act on. While it has none, the panels' key is the program's. */
  usable(usable: PanelKeysUsable): void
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
  /** The panel window that `contents` are in, by its name, or null for Floti's. */
  panelWindow: (contents: WebContents) => string | null
  /** Fills the screen with a panel window, or gives it its size back. */
  zoom: (name: string) => void
  /** Brings Floti's window to the front. */
  goHome: () => void
  tell: (state: PanelKeysState) => void
}

export function createPanelKeys({ panelKey, window, panelWindow, zoom, goHome, tell }: PanelKeysDeps): PanelKeys {
  /** The window the next key is the panels' in: a panel window's name, null for Floti's, or false while it is not. */
  let on: string | null | false = false
  let hasPanel = false
  /** The panel windows with something drawn over their panel. */
  const covered = new Set<string>()
  let recording: ((key: string | null) => void) | null = null
  /** The key taken last: held down, it repeats, and none of that is for the program either. */
  let taken: string | null = null

  const recorded = (key: string | null): void => {
    recording?.(key)
    recording = null
  }

  const say = (at: string | null, isOn: boolean, command: PanelKeysState['command'] = null): void =>
    tell({ on: isOn, command, ...(at === null ? {} : { window: at }) })

  const end = (): void => {
    if (on === false) return
    const at = on
    on = false
    say(at, false)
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
      const at = panelWindow(contents)
      if (on !== at) end()
      if (on === false) {
        if (isHeld) return take()
        taken = null
        if (!isPanels || (at === null ? !hasPanel : covered.has(at)) || input.isAutoRepeat) return false
        on = at
        say(at, true)
        return take()
      }
      if (isPanels) {
        if (isHeld) return take()
        end()
        taken = null
        return false
      }
      const command = panelCommand(input)
      if (at !== null) {
        end()
        if (command?.do === 'zoom') zoom(at)
        else if (command?.do === 'go') goHome()
        else if (command?.do === 'float' || command?.do === 'close') say(at, false, command)
        return take()
      }
      if (isHeld && !staysOn(command)) return take()
      on = staysOn(command) ? at : false
      // The window gives the keyboard to the panel it lands in, which a page of its own would keep.
      const own = window()
      if (command !== null && command.do !== 'restore' && own !== null && own !== contents) own.focus()
      say(at, on !== false, command)
      return take()
    },

    usable({ isUsable, window: name }) {
      if (name === undefined) hasPanel = isUsable
      else if (isUsable) covered.delete(name)
      else covered.add(name)
      if (!isUsable && on === (name ?? null)) end()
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
