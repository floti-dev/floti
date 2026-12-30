import { useState } from 'react'
import { vi } from 'vitest'
import { Cell, type Attachment, type ConversationView, type OutboxView, type Outgoing, type Revealing, type Row, type ToolBlock } from '@floti/core/chat'
import { Chat } from './Chat'
import { ChatPlace } from './place'
import type { ChatActions, ChatProps, DrawnPicture } from './types'

export const AT = new Date(2026, 11, 27, 9, 6).getTime()

export const said = (id: string, text: string, more: Partial<Pick<Extract<Row, { kind: 'text' }>['block'], 'pictures'>> = {}): Row => ({
  kind: 'text',
  key: id,
  block: { kind: 'user', id, at: AT, text, ...more }
})
export const answered = (id: string, text: string): Row => ({ kind: 'text', key: id, block: { kind: 'assistant', id, at: AT, text } })
export const tool = (id: string, name: string, summary: string, more: Partial<ToolBlock> = {}): ToolBlock => ({
  kind: 'tool',
  id,
  at: AT,
  name,
  summary,
  state: 'done',
  output: null,
  ...more
})
export const outgoing = (key: string, text: string, more: Partial<Outgoing> = {}): Outgoing => ({
  key,
  text,
  pictures: [],
  pictureCount: 0,
  standing: 'queued',
  unsure: false,
  again: false,
  behindTyping: false,
  canSendNow: false,
  duringTurn: false,
  cancelling: false,
  reason: null,
  at: null,
  after: null,
  ...more
})
export const attachment = (key: string): Attachment => ({ key, thumb: new Cell(null), ready: Promise.resolve(null), drop: () => {} })

export const actions = () =>
  ({
    onEarlier: vi.fn(),
    onLatest: vi.fn(),
    onShowAll: vi.fn(),
    onWrite: vi.fn(),
    onSwap: vi.fn(),
    onSend: vi.fn(),
    onStop: vi.fn(),
    onAddPictures: vi.fn(),
    onRemovePicture: vi.fn(),
    onAddFile: vi.fn(),
    onCancel: vi.fn(),
    onSendNow: vi.fn(),
    onDismiss: vi.fn(),
    onSendAgain: vi.fn(),
    onAnswer: vi.fn(),
    onTerminal: vi.fn(),
    onOpenLink: vi.fn(),
    onOpenArtifact: vi.fn(),
    onOpenChild: vi.fn(),
    onOpenFile: vi.fn(),
    onOpenLinked: vi.fn(),
    onCopy: vi.fn(() => Promise.resolve(true))
  }) satisfies ChatActions

export const EMPTY: OutboxView = { draft: '', pictures: [], trouble: null, items: [], sends: 0, back: null, improved: null }
export const talk = (rows: readonly Row[], earlier: ConversationView['earlier'] = 'none'): ConversationView => ({ phase: 'ready', rows, earlier })
export const PICTURE: DrawnPicture = { width: 4, height: 3, url: 'data:image/png;base64,AAAA', release: () => {} }

export const chatProps = (more: Partial<ChatProps> = {}): ChatProps => ({
  agent: { backend: 'claude-code', name: 'Claude Code' },
  name: 'Clip editor',
  folder: '/work/cove',
  place: new ChatPlace(),
  conversation: talk([]),
  revealing: new Cell<Revealing | null>(null),
  enters: () => false,
  outbox: EMPTY,
  commands: [],
  takesPictures: true,
  facts: { model: null, project: null, branch: null, context: null },
  status: null,
  stop: null,
  request: null,
  asks: null,
  ended: null,
  live: true,
  main: true,
  pictures: { shown: () => new Cell({ state: 'shown', picture: PICTURE }), want: () => () => {} },
  artifacts: null,
  childSessions: new Map(),
  linkedPages: null,
  actions: actions(),
  ...more
})

/** A chat whose box keeps what is written in it, as its outbox would. */
export function Written(props: ChatProps): React.JSX.Element {
  const [draft, setDraft] = useState(props.outbox.draft)
  const [steady] = useState<ChatActions>(() => ({
    ...props.actions,
    onWrite: (text) => {
      props.actions.onWrite(text)
      setDraft(text)
    }
  }))
  return <Chat {...props} actions={steady} outbox={{ ...props.outbox, draft }} />
}
