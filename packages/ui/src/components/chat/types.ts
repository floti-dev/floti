import type { SessionDoing } from '@floti/core/types'
import type { SessionPrompt } from '@floti/core/chat'
import type { Command, ContextFacts, ConversationView, Drawn, OutboxView, PageFinder, PictureOf, PromptState, Published, Revealing, Shown, StopStanding, Store } from '@floti/core/chat'
import type { ChatPlace } from './place'
import type { SideActs, SideHolds } from './side/sections'
import type { TalkView } from '../speech/types'

/** A picture as an address the page can draw. */
export interface DrawnPicture extends Drawn {
  readonly url: string
}

/** The pictures of a conversation. Each is read once somebody looks at it: small, or `whole`. */
export interface ChatPictures {
  shown(picture: PictureOf, whole: boolean): Store<Shown<DrawnPicture>>
  /** Somebody looks at it, until they call what this answers. */
  want(picture: PictureOf, whole: boolean): () => void
}

/** What the session is doing, under what was said. */
export type ChatStatus =
  | {
      readonly state: 'working'
      readonly since: number | null
      /** What a local model does before it answers, and how far that is, 0 to 100. */
      readonly doing?: SessionDoing | undefined
      readonly progress?: number | undefined
    }
  | { readonly state: 'error'; readonly says: string | null }

/** What is said under the message box. Each is null where it is not known. */
export interface ChatFacts {
  /** The model that answers, as people call it. */
  readonly model: string | null
  readonly project: string | null
  readonly branch: string | null
  readonly context: ContextFacts | null
}

/** A child session the user can go to. */
export interface ChatChild {
  readonly id: number
  /** What it is called now. */
  readonly label: string
}

export interface ChatActions {
  /** Draws further back. */
  onEarlier: () => void
  /** Draws only the end again. */
  onLatest: () => void
  /** Shows at once what is being shown as typed. */
  onShowAll: () => void
  onWrite: (draft: string) => void
  onSend: () => void
  onStop: () => void
  onAddPictures: (files: readonly File[]) => void
  onRemovePicture: (key: string) => void
  /** Chooses a file whose path goes into the message. Absent where no file of the session's computer can be chosen from here. */
  onAddFile?: (() => void) | undefined
  /** Takes back a message that waits. */
  onCancel: (key: string) => void
  onSendNow: (key: string) => void
  onDismiss: (key: string) => void
  onSendAgain: (key: string) => void
  onAnswer: (prompt: SessionPrompt, answer: SessionPrompt['answers'][number]) => void
  /** Shows the session's terminal. */
  onTerminal: () => void
  onOpenLink: (url: string) => void
  onOpenArtifact: (artifact: Published) => void
  onOpenChild: (child: number) => void
  /** Opens a file by its path, which may be said from the session's folder on, at a line where one is known; one past the last is the last. */
  onOpenFile: (path: string, line: number | null) => void
  /** Opens a plugin's page the session is about, by its link. */
  onOpenLinked: (link: string) => void
  /** Puts text on the clipboard; false when it was refused. */
  onCopy: (text: string) => Promise<boolean>
}

export interface ChatProps {
  /** The program that answers. */
  agent: { readonly backend: string; readonly name: string }
  /** What the session is called: whom a message is for. */
  name: string
  /** The session's folder, which its paths are said from. */
  folder: string | null
  /** Where the user is in the chat. Kept by whoever draws it, so it is there when the chat is drawn again. */
  place: ChatPlace
  conversation: ConversationView
  /** The answer being shown as typed. */
  revealing: Store<Revealing | null>
  /** Whether a row came in just now. True once for each. */
  enters: (key: string) => boolean
  /** What is written, and what was sent and is not in the conversation yet. */
  outbox: OutboxView
  /** The commands the session takes. */
  commands: readonly Command[]
  takesPictures: boolean
  facts: ChatFacts
  status: ChatStatus | null
  /** Where Stop stands, or null where there is nothing to stop. */
  stop: StopStanding | null
  /** The request the session waits on. */
  request: { readonly prompt: SessionPrompt; readonly state: PromptState } | null
  /** What the session waits on where only its terminal can answer. */
  asks: string | null
  /** The session has ended: how, and the way to go on with it. */
  ended: { readonly says: string; readonly onResume: (() => void) | null } | null
  /** Whether the session can be written to now. */
  live: boolean
  /** Whether the window's one main button may be here. */
  main: boolean
  pictures: ChatPictures
  /** The titles of the artifacts there are, by id, or null while that is not known. */
  artifacts: ReadonlyMap<string, string> | null
  /**
   * The child sessions there are, by the name each was started with. The same
   * object while they are the same: every row is drawn with it.
   */
  childSessions: ReadonlyMap<string, ChatChild>
  /** Finds the words that stand for the plugin pages the session is about, or null where there are none. The same object while they are the same. */
  linkedPages: PageFinder | null
  /** What the session has beside its conversation: at the chat's side where there is room, or in a line over the message box. */
  side?:
    | {
        readonly holds: SideHolds
        readonly acts: SideActs
        /** The user hid it. */
        readonly hidden: boolean
        /** Told whether the chat has room for a side and something to put there, which is when it can be hidden and shown. Its identity holds. */
        readonly onOffered: (offered: boolean) => void
      }
    | undefined
  /** Talking in the message box. Absent where this computer cannot listen. */
  talk?: TalkView | undefined
  /** The message box, for whoever gives it the keyboard. */
  boxRef?: React.Ref<HTMLTextAreaElement> | undefined
  /** The same object while its calls mean the same: every row is drawn with it. */
  actions: ChatActions
}
