import { useCallback, useState } from 'react'

const keyOf = (host: string, session: number): string => `${host}/${String(session)}`

export interface ChatSides {
  /** Whether a session's chat is on show with room for a side and something in it. */
  isOffered: (host: string, session: number) => boolean
  onOffered: (host: string, session: number, offered: boolean) => void
}

/** Which chats have a side to hide or show, as each says of itself: only it knows how wide it is and what it holds. */
export function useChatSides(): ChatSides {
  const [offered, setOffered] = useState<ReadonlySet<string>>(new Set())
  const onOffered = useCallback((host: string, session: number, isOffered: boolean) => {
    const key = keyOf(host, session)
    setOffered((current) => {
      if (current.has(key) === isOffered) return current
      const next = new Set(current)
      if (isOffered) next.add(key)
      else next.delete(key)
      return next
    })
  }, [])
  return { isOffered: (host, session) => offered.has(keyOf(host, session)), onOffered }
}
