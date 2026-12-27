import type { ChannelListener } from '@floti/core/chat'
import { HostConnectionEnded, type HostConnection, type HostSubscription, type KeyOf } from '../../../../shared/host/client'
import type { FollowedChannel } from '../../../../shared/ipc'
import { forAction, type HostReach } from './history'
import type { HostAdapter } from './router'

/**
 * What a session's chat asks of its host and follows there, in the protocol's
 * own shapes, which the chat's logic (`@floti/core/chat`) takes.
 */
export type ChatsAdapter = HostAdapter & {
  /**
   * Follows one session's channel over every connection to the host while it
   * lasts: `listener` is given the whole state first, and again after each
   * reconnect. A host that does not serve it is told once.
   */
  follow<C extends FollowedChannel>(
    channel: C,
    hostSessionId: number,
    listener: ChannelListener<C>
  ): { unsubscribe(): void }
}

export function createChatsAdapter(link: HostReach): ChatsAdapter {
  const act = forAction(link)
  /** Subscribes one of the followed again, on a new connection. */
  const followed = new Set<(connection: HostConnection) => void>()
  let current: HostConnection | null = null

  link.onConnected((connection) => {
    current = connection
    for (const begin of [...followed]) begin(connection)
  })

  return {
    requests: {
      'conversation:before': async (ask) => (await link.connection()).request('conversation:before', ask),
      'conversation:picture': async (ask) => (await link.connection()).request('conversation:picture', ask),
      'session:commands': async (ask) => (await link.connection()).request('session:commands', ask),
      'session:enqueue': async (ask) => (await act()).request('session:enqueue', ask),
      'session:picture': async (ask) => (await act()).request('session:picture', ask),
      'session:cancelQueued': async (ask) => (await act()).request('session:cancelQueued', ask),
      'session:answerPrompt': async (ask) => (await act()).request('session:answerPrompt', ask),
      'session:interrupt': async (ask) => (await act()).request('session:interrupt', ask)
    },
    follow(channel, hostSessionId, listener) {
      let subscription: HostSubscription | null = null
      const begin = (connection: HostConnection): void => {
        subscription?.unsubscribe()
        subscription = connection.subscribe(
          channel,
          {
            snapshot: (state) => listener.snapshot?.(state),
            event: (event) => listener.event(event),
            error: (error) => {
              // It begins again on the next connection.
              if (error instanceof HostConnectionEnded) return
              followed.delete(begin)
              listener.refused?.(error.message)
            }
          },
          // Every followed channel is keyed by its session.
          ...([{ hostSessionId }] as unknown as KeyOf<typeof channel>)
        )
      }
      followed.add(begin)
      if (current !== null) begin(current)
      // Following is reason enough to connect.
      else void link.connection().catch(() => undefined)
      return {
        unsubscribe: () => {
          followed.delete(begin)
          subscription?.unsubscribe()
        }
      }
    }
  }
}
