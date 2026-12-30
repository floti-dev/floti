import type { Store } from '@floti/core/chat'
import type { TalkHeard, TalkSays } from '@floti/core/speech'

export interface TalkActs {
  /** The microphone was pressed, and let go. */
  onPress: () => void
  onRelease: () => void
  /** The microphone was pressed from the keyboard, which has no length. */
  onToggle: () => void
  onDiscard: () => void
  /** Turns Speech dictation on, or tries again what failed. */
  onTurnOn: () => void
  /** What stands at the microphone was put away. */
  onAway: () => void
  /** The words that went nowhere are copied, or thrown away. */
  onCopy: () => void
  onDrop: () => void
}

/** Talking in one place: a message box, or a terminal's panel. */
export interface TalkView {
  readonly doing: 'rest' | 'listening' | 'writing'
  readonly heard: Store<TalkHeard>
  /** How much of Speech dictation is here, while it is downloaded. */
  readonly download: { readonly here: number; readonly bytes: number } | null
  readonly says: TalkSays | null
  readonly acts: TalkActs
}
