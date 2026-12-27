import { createContext, use, useState } from 'react'
import type { Revealing, Store } from '@floti/core/chat'
import type { ChatPlace } from './place'
import type { ChatActions, ChatPictures, ChatProps } from './types'

/** What every row of a chat is drawn with. It stays the same object while none of it changes. */
export interface ChatWorld extends Pick<ChatProps, 'agent' | 'folder' | 'artifacts' | 'enters'> {
  readonly place: ChatPlace
  readonly revealing: Store<Revealing | null>
  readonly pictures: ChatPictures
  readonly actions: ChatActions
  /** What the user pressed is about to change its height: it stays where it is. */
  readonly holds: (pressed: Element) => void
}

export const ChatContext = createContext<ChatWorld | null>(null)

export function useChatWorld(): ChatWorld {
  const world = use(ChatContext)
  if (world === null) throw new Error('A part of a chat was drawn outside one.')
  return world
}

/** Something the user opened, which stays so while it is scrolled away. */
export function useOpened(id: string): [open: boolean, set: (open: boolean, pressed: Element) => void] {
  const { place, holds } = useChatWorld()
  const [open, setOpen] = useState(() => place.isOpen(id))
  return [
    open,
    (next, pressed) => {
      holds(pressed)
      place.setOpen(id, next)
      setOpen(next)
    }
  ]
}
