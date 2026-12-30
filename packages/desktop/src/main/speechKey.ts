import type { Input, WebContents } from 'electron'
import { isLoneKey, isModifierPress, panelKeyOf, placeOf } from '@floti/core/types'
import type { SpeechKeyNow, SpeechKeyTold } from '../shared/speechKey'

/**
 * The key that is held to talk (`speechKey`, the right Ctrl unless it is
 * changed), heard in main before what has the keyboard, as the panels' key is.
 * Main says only what the key does; how long it is held, and what that means,
 * is the window's to know.
 *
 * A modifier alone is let through to the program under it, which makes nothing
 * of one, and with any other key it is that shortcut. A key that types or does
 * something of its own is taken, and only where the window said it can talk.
 */
export interface SpeechKey {
  /** Reads a key on its way to `contents`. True when it was taken and is nobody else's. */
  press(contents: WebContents, event: { preventDefault: () => void }, input: Input): boolean
  now(now: SpeechKeyNow): void
  /** The mouse was pressed, or its wheel turned. */
  pressed(): void
  /** Its window lost the keyboard: the release will not be seen. */
  leave(): void
}

export interface SpeechKeyDeps {
  /** The key, read at every press, so that a change holds at once. */
  speechKey: () => string
  /** Whether a key is one of Floti's others, which come first. */
  isTaken: (key: string) => boolean
  /** Whether a new key is asked for in Settings, which then has every press. */
  isRecording: () => boolean
  /** The panel window that `contents` are in, by its name, or null for Floti's. */
  panelWindow: (contents: WebContents) => string | null
  tell: (told: SpeechKeyTold) => void
  now?: () => number
}

/** How long after the last one a repeat of a held key can come: the longest wait Windows can be set to is a second. */
const REPEATS_WITHIN_MS = 1500

const MODIFIERS = ['control', 'alt', 'shift', 'meta'] as const
type Modifier = (typeof MODIFIERS)[number]
const MODIFIER = /^(Control|Alt|Shift|Meta)(?:Left|Right)$/

export function createSpeechKey({ speechKey, isTaken, isRecording, panelWindow, tell, now = Date.now }: SpeechKeyDeps): SpeechKey {
  let takes: SpeechKeyNow = { takesKey: [], isOn: false }
  /** The key while it is down and nothing else was pressed. */
  let held: { code: string; window: string | null } | null = null
  /** The key pressed last, and when: held down, it repeats. */
  let last: { code: string; at: number } | null = null
  /** The keys that are down, and when each was last heard. */
  const down = new Map<string, number>()
  /** Keys taken on their way down, whose repeats and release are nobody else's either. */
  const taken = new Set<string>()

  const say = (did: SpeechKeyTold['did'], window: string | null): void => tell({ did, ...(window === null ? {} : { window }) })
  const end = (did: 'up' | 'other' | 'left' | 'escape'): void => {
    if (held === null) return
    const { window } = held
    held = null
    say(did, window)
  }

  /**
   * Keeps which keys are down. A release can be lost, to a program that hooks
   * the keyboard or, on macOS, to Command held with it: a modifier is up once a
   * key comes without it, and any other key once it has not repeated for as
   * long as a repeat can take.
   */
  const follow = (input: Input): void => {
    for (const [code, at] of down) {
      const modifier = MODIFIER.exec(code)?.[1]?.toLowerCase() as Modifier | undefined
      if (modifier === undefined ? now() - at >= REPEATS_WITHIN_MS : !input[modifier]) down.delete(code)
    }
    if (input.type === 'keyDown') down.set(input.code, now())
    else down.delete(input.code)
  }

  /** Whether the press is of the key and of nothing with it. */
  const isKey = (input: Input, key: string): boolean => {
    if (!isLoneKey(key)) return panelKeyOf(input) === key
    if (input.code !== key) return false
    const own = key.replace('Right', '').toLowerCase()
    return MODIFIERS.every((modifier) => modifier === own || !input[modifier]) && [...down.keys()].every((code) => code === key)
  }

  return {
    press(contents, event, pressedKey) {
      const input = { ...pressedKey, code: placeOf(pressedKey) }
      const isRepeat = input.isAutoRepeat && last?.code === input.code && now() - last.at < REPEATS_WITHIN_MS
      follow(input)
      if (input.type === 'keyDown') last = { code: input.code, at: now() }
      const take = (): true => {
        event.preventDefault()
        taken.add(input.code)
        return true
      }
      if (input.type === 'keyUp') {
        if (held?.code === input.code) end('up')
        if (last?.code === input.code) last = null
        if (!taken.delete(input.code)) return false
        event.preventDefault()
        return true
      }
      if (input.type !== 'keyDown' || isRecording()) return false

      // A program that hooks the keyboard can keep a key's release from Windows, which then calls each new press a repeat.
      if (isRepeat) return taken.has(input.code) ? take() : false
      taken.delete(input.code)
      const window = panelWindow(contents)

      if (input.code === 'Escape' && (takes.isOn || held !== null)) {
        held = null
        say('escape', window)
        return take()
      }
      const key = speechKey()
      if (!isKey(input, key) || isTaken(key)) {
        // The modifiers of a key with some go up and down round it.
        if (held !== null && (isLoneKey(key) || !isModifierPress(input))) end('other')
        return false
      }
      if (!takes.takesKey.includes(window)) return false
      if (held?.code === input.code) {
        // Its release never came: this press stands for it.
        end('up')
      } else {
        held = { code: input.code, window }
        say('down', window)
      }
      return isLoneKey(key) ? false : take()
    },

    now(next) {
      takes = next
    },
    pressed: () => end('other'),
    leave() {
      taken.clear()
      down.clear()
      end('left')
    }
  }
}
