import { createContext, use, useState } from 'react'
import { useHostFacts, useHostSession } from '../../hosts'
import { PicturesContext } from '../../pictures/context'

/** The program that answers in the chat. */
export interface Author {
  /** Its id, which its mark goes by. */
  readonly backend: string
  readonly name: string
}

/** Who answers in the chat, or null where that is not known. */
export const AuthorContext = createContext<Author | null>(null)

/** The author of the chat it is in, the one that is given where it is no running session's, kept once its session has ended or its host is away. */
export function useAuthor(): Author | null {
  const given = use(AuthorContext)
  const chat = use(PicturesContext)
  const host = chat?.host ?? null
  const names = useHostFacts(host)?.backends
  const session = useHostSession(host, chat?.sessionId ?? 0)
  const [held, setHeld] = useState<Author | null>(null)
  const backend = session?.backend ?? held?.backend
  if (given || backend === undefined) return given
  const told = names?.find(({ id }) => id === backend)?.name
  const name = told ?? held?.name ?? backend
  if (held?.backend !== backend || held.name !== name) setHeld({ backend, name })
  return held
}
