import { useEffect, type JSX } from 'react'
import { LOCAL_HOST_KEY } from '@floti/core/types'
import { SessionDetails, type SessionDetailsProps } from '@floti/ui'
import { remoteHosts } from './bridge'
import type { RemoteHostView } from './host/remoteHosts'
import type { ForwardedPorts } from './useForwardedPorts'
import type { LiveSessionsState } from './useLiveSessions'

export interface SessionDetailsDialogProps extends Omit<SessionDetailsProps, 'resources' | 'forwards'> {
  /** The host the session is on. */
  host: string
  here: Pick<LiveSessionsState, 'resources' | 'watch'>
  /** What the window has of the host, where it is another computer's. */
  there: Pick<RemoteHostView, 'resources'> | undefined
  ports: ForwardedPorts
}

/**
 * A session's Details. Its processes and ports are read only while this is
 * open: one pass costs its host a program that runs for 400 ms.
 */
export function SessionDetailsDialog({ host, here, there, ports, ...details }: SessionDetailsDialogProps): JSX.Element {
  const isLocal = host === LOCAL_HOST_KEY
  const id = details.record?.id ?? null
  const { watch } = here
  const isWatching = id !== null && details.record?.status === 'running'
  useEffect(() => {
    if (!isWatching) return undefined
    const look = isLocal ? watch : (on: boolean): void => remoteHosts.watch(on)
    look(true)
    return () => look(false)
  }, [isWatching, isLocal, watch])

  const key = `${host}:${String(id)}`
  return (
    <SessionDetails
      {...details}
      resources={id === null ? null : ((isLocal ? here : there)?.resources.get(id) ?? null)}
      forwards={
        isLocal || id === null
          ? undefined
          : {
              forwarded: new Map(ports.forwards.flatMap((each) => (each.host === host && each.session === id ? [[each.port, each.local] as const] : []))),
              problem: ports.portProblems.get(key) ?? null,
              onOpen: (port) => ports.openRemotePort(host, id, key, port)
            }
      }
    />
  )
}
