import { useEffect, type JSX } from 'react'
import { LOCAL_HOST_KEY } from '@floti/core/types'
import { SessionDetails, type SessionDetailsProps } from '@floti/ui'
import { useLocalModelsFor } from './HostLocalModels'
import type { RemoteHostView } from './host/remoteHosts'
import type { ForwardedPorts } from './useForwardedPorts'
import type { LiveSessionsState } from './useLiveSessions'

export interface SessionDetailsDialogProps extends Omit<SessionDetailsProps, 'resources' | 'forwards' | 'localModels'> {
  /** The host the session is on. */
  host: string
  here: Pick<LiveSessionsState, 'resources'>
  /** Has the session's own host look at its processes and ports, or stop. */
  onLook: (host: string, on: boolean) => void
  /** What the window has of the host, where it is another computer's. */
  there: Pick<RemoteHostView, 'resources'> | undefined
  ports: ForwardedPorts
}

/**
 * A session's Details. Its processes and ports are read only while this is
 * open: one pass costs its host a program that runs for 400 ms.
 */
export function SessionDetailsDialog({ host, here, onLook, there, ports, ...details }: SessionDetailsDialogProps): JSX.Element {
  const isLocal = host === LOCAL_HOST_KEY
  const id = details.record?.id ?? null
  const isWatching = id !== null && details.record?.status === 'running'
  useEffect(() => {
    if (!isWatching) return undefined
    onLook(host, true)
    return () => onLook(host, false)
  }, [isWatching, host, onLook])

  const localModels = useLocalModelsFor(host, details.record?.launchedAs?.model)
  const key = `${host}:${String(id)}`
  return (
    <SessionDetails
      {...details}
      localModels={localModels}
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
