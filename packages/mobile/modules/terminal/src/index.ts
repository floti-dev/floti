import { requireNativeView } from 'expo'
import type { ComponentType } from 'react'
import type { NativeSyntheticEvent, ViewProps } from 'react-native'

export interface TerminalViewProps extends ViewProps {
  /** Which terminal of the core's. Set once: another terminal is another view. */
  terminal: { readonly host: string; readonly kind: 'session' | 'plain'; readonly id: number }
  /** Whether the user is looking at it. It draws nothing new while they are not. */
  showing: boolean
  /** Whether the session is laid out for the phone, so a smaller text has room for more of it. */
  fits: boolean
  /** The size to read at, in dp. A pinch changes it by itself. */
  textSize: number
  /** The largest screen that shows whole at the size to read. Told again when that changes. */
  onRoom(event: NativeSyntheticEvent<{ readonly cols: number; readonly rows: number }>): void
  /** A pinch left another size to read at. */
  onTextSize(event: NativeSyntheticEvent<{ readonly size: number }>): void
}

/**
 * A terminal as the core has it, drawn without JavaScript. It is dragged,
 * pinched and double tapped by itself, and one that is made again for the same
 * terminal is where the last one was.
 */
export const TerminalView: ComponentType<TerminalViewProps> = requireNativeView<TerminalViewProps>('FlotiTerminal')
