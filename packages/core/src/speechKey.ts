import { isPanelKey, panelKeyLabel } from './panelKey'

/**
 * The key that is held to talk, as the `speechKey` setting holds it: a
 * modifier at the right alone, by its DOM `code` (`ControlRight`), or a key
 * that could be the panels', as `panelKey.ts` writes it.
 */

export const DEFAULT_SPEECH_KEY = 'ControlRight'
/** On a Mac, whose keyboards have no Ctrl at the right. */
export const MAC_SPEECH_KEY = 'AltRight'

/** The key the setting stands for: null is the standard one of the OS the window runs on. */
export const speechKeyIn = (setting: string | null, mac: boolean): string => setting ?? (mac ? MAC_SPEECH_KEY : DEFAULT_SPEECH_KEY)

/** Whether a key is a modifier that can be held to talk by itself. Those at the left are held for shortcuts and capitals all day. */
export const isLoneKey = (value: string): boolean => /^(?:Control|Alt|Shift|Meta)Right$/.test(value)

/** Whether `value` is a key that can be held to talk. */
export const isSpeechKey = (value: string): boolean => isLoneKey(value) || isPanelKey(value)

const LONE_NAMES: Readonly<Record<string, readonly [name: string, mac: string]>> = {
  ControlRight: ['Ctrl', 'Control'],
  AltRight: ['Alt', 'Option'],
  ShiftRight: ['Shift', 'Shift'],
  MetaRight: ['Windows', 'Command']
}

/** The key as people read it: `Right Ctrl`, or `Right Option` on a Mac. */
export function speechKeyLabel(value: string, mac: boolean): string {
  const names = LONE_NAMES[value]
  return names === undefined ? panelKeyLabel(value, mac) : `Right ${names[mac ? 1 : 0]}`
}
