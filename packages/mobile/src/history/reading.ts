import type {
  ArchivedConversation,
  ConversationSnapshot
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { type HostRuntime, type HostState, RequestFailed } from '../runtime/types'
import type { Conversation } from '../../../core/src/chat/conversation'
import type { PastSession } from './past'

type ReadingHost = Pick<HostRuntime, 'state' | 'request' | 'show' | 'subscribe'>

/**
 * Reads what was said in a past session into `conversation`: from its agent's
 * own record where the host ran it, the end first, and else the text the host
 * keeps of it. Answers how to stop.
 */
export function readPast(host: ReadingHost, { sessionId, conversationId }: PastSession, conversation: Conversation): () => void {
  if (sessionId !== null) {
    const leave = host.show(sessionId)
    const following = host.subscribe('session:conversation', { hostSessionId: sessionId }, conversation)
    return () => {
      following.unsubscribe()
      leave()
    }
  }
  let over = false
  /** The connection it was asked on, or null once it was answered. */
  let asked: HostState | null = null
  const ask = () => {
    const state = host.state.get()
    if (over || state.state !== 'online' || state === asked) return
    asked = state
    host.request('archive:conversation', { sessionId: conversationId }).then(
      (archived) => {
        if (over) return
        stop()
        conversation.snapshot(snapshotOf(archived))
      },
      (error: unknown) => {
        // One whose connection ended is asked again on the next.
        if (over || (error instanceof RequestFailed && error.kind === 'offline')) return ask()
        stop()
        conversation.refused()
      }
    )
  }
  const unfollow = host.state.subscribe(ask)
  const stop = () => {
    over = true
    unfollow()
  }
  ask()
  return stop
}

/** What the host kept of a conversation, as a chat. Nothing kept is not that nothing was said. */
function snapshotOf(archived: ArchivedConversation | null): ConversationSnapshot {
  const messages = archived?.messages ?? []
  return {
    state: messages.length > 0 ? 'ready' : 'unknown',
    conversationId: archived?.sessionId ?? null,
    blocks: messages.map(({ uuid, role, at, text, thinking }) => ({
      id: uuid,
      at,
      kind: role === 'user' ? 'user' : thinking ? 'thinking' : 'assistant',
      text
    })),
    hasEarlier: false
  }
}
