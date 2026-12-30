import type { Store } from '@floti/core/chat'

/** What was heard so far. */
export interface TalkHeard {
  /** How loud it was, from 0 to 1, the latest last. */
  readonly levels: readonly number[]
  readonly seconds: number
}

/** What stands at the microphone, over the box or under the header. */
export type TalkSays =
  /** Speech to text is off: how large it is, or null where it is on the disk already. */
  | { readonly what: 'offer'; readonly bytes: number | null }
  /** Why nothing was written, and whether it can be tried again there. */
  | { readonly what: 'trouble'; readonly text: string; readonly canRetry: boolean }
  /** Why the words went nowhere, and the words, to copy. */
  | { readonly what: 'lost'; readonly text: string; readonly words: string }

export interface TalkActs {
  /** The microphone was pressed, and let go. */
  onPress: () => void
  onRelease: () => void
  /** The microphone was pressed from the keyboard, which has no length. */
  onToggle: () => void
  onDiscard: () => void
  /** Turns speech to text on, or tries again what failed. */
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
  /** How much of speech to text is here, while it is downloaded. */
  readonly download: { readonly here: number; readonly bytes: number } | null
  readonly says: TalkSays | null
  readonly acts: TalkActs
}
