import { requireNativeModule, requireNativeView } from 'expo'
import type { ComponentType, Ref } from 'react'
import type { NativeSyntheticEvent, ViewProps } from 'react-native'

/** What the keyboard typed: `text`, or without any the named `key`, `times` times. */
export interface TypedStroke {
  readonly key: string
  readonly text: string
  readonly times: number
  readonly ctrl: boolean
  readonly alt: boolean
  readonly shift: boolean
  /** Whether `text` was put there whole, with lines or control characters in it, and is no typing. */
  readonly pasted: boolean
}

/** Steps of the wheel over a cell, which is counted from 1. More than 0 goes to what is older. */
export interface WheelSteps {
  readonly steps: number
  readonly col: number
  readonly row: number
}

export interface TerminalViewRef {
  /**
   * Something is typed that does not come from the keyboard, which begins a new
   * line for it. Answers the text it was still composing, to be typed first.
   */
  forget(): Promise<string>
  /** Lets go of what is selected. */
  unselect(): Promise<void>
}

export interface TerminalViewProps extends ViewProps {
  ref?: Ref<TerminalViewRef>
  /** Which terminal of the core's. Set once: another terminal is another view. */
  terminal: { readonly host: string; readonly kind: 'session' | 'plain'; readonly id: number }
  /** Whether the user is looking at it. It draws nothing new while they are not, and has no keyboard. */
  showing: boolean
  /** Whether it can be typed into. */
  types: boolean
  /** Whether the keyboard may correct what is typed. */
  corrects: boolean
  /** Whether the session is laid out for the phone, so a smaller text has room for more of it. */
  fits: boolean
  /** The size to read at, in dp. A pinch changes it by itself. */
  textSize: number
  /** How much of its foot is covered now, in dp. What is in view goes up by as much. */
  covered?: number
  /** How much is once nothing moves. A full-screen program is given the room over it. */
  rests: number
  /** The largest screen that shows whole at the size to read. Told again when that changes. */
  onRoom(event: NativeSyntheticEvent<{ readonly cols: number; readonly rows: number }>): void
  /** A pinch left another size to read at. */
  onTextSize(event: NativeSyntheticEvent<{ readonly size: number }>): void
  /** The keyboard typed something. They come in order, one at a time. */
  onTyped(event: NativeSyntheticEvent<TypedStroke>): void
  /** The keyboard asks for what was copied. */
  onPaste(): void
  /** A drag scrolls a full-screen program whose wheel the host takes for keys. Any other is sent its steps by the core. */
  onWheel(event: NativeSyntheticEvent<WheelSteps>): void
  /** Something is selected, or nothing any more. */
  onSelects(event: NativeSyntheticEvent<{ readonly on: boolean }>): void
  /** A web address in the text was tapped. */
  onLink(event: NativeSyntheticEvent<{ readonly url: string }>): void
}

/**
 * A terminal as the core has it, drawn without JavaScript. It is dragged,
 * pinched and double tapped by itself, a tap opens the keyboard or a link, and
 * holding it selects text, with the phone's own bar to copy it. The app turns
 * with the phone while this is shown. One that is made again for the same terminal is where the last one was.
 */
export const TerminalView: ComponentType<TerminalViewProps> = requireNativeView<TerminalViewProps>('FlotiTerminal')

interface TerminalModule {
  tick(): void
  wear(ground: number, text: number, cursor: number, selection: number): void
}
const terminals = requireNativeModule<TerminalModule>('FlotiTerminal')

/** The light tap of one step. */
export const tick: () => void = terminals.tick

/**
 * What nobody coloured, in every terminal: its ground, its text, its cursor and
 * what lies under selected text, as Android's ints. Said before a view is there.
 */
export const wear: (ground: number, text: number, cursor: number, selection: number) => void = terminals.wear
