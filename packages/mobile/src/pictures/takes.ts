import { useState } from 'react'
import { hostTakesPictures } from '../../../core/src/chat/pictures'
import { PLAIN_BACKEND } from '../launch/draft'
import type { HostSession, HostState } from '../runtime/types'

export { hostTakesPictures }

/** Whether a session has an agent to look at one: a plain command line has none. */
export function sessionTakesPictures({ command, backend }: Pick<HostSession, 'command' | 'backend'>): boolean {
  return command === null && backend !== PLAIN_BACKEND
}

/** Whether a message to `session` can have pictures, by what its host last said. */
export function useTakesPictures(state: HostState, session: HostSession | null): boolean {
  const says = state.state === 'online' ? hostTakesPictures(state.welcome) : null
  const [said, setSaid] = useState(says)
  if (says !== null && says !== said) setSaid(says)
  return (says ?? said ?? false) && session !== null && sessionTakesPictures(session)
}
