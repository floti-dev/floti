import { useMemo, type JSX, type ReactNode } from 'react'
import { LOCAL_MODEL_PREFIX, type LocalModel } from '@floti/core/types'
import { LocalModelsContext, ModelProvidersContext } from '@floti/ui'
import type { DesktopBridge } from '../../../shared/ipc'
import { bridgeFor } from './bridge'
import { useHostStates } from './useHostStates'

export interface HostLocalModelsProps {
  host: string
  /** Opens that host's Local models page; null where leaving would lose what is being edited. */
  onSetUp: (() => void) | null
  /** Opens a program's sign-in on that host; left out where leaving would lose what is being edited. */
  onConnect?: (program: string) => void
  children: ReactNode
  bridges?: (host: string) => DesktopBridge
}

/**
 * The local models of a session's host, for the name of its `model`. The host
 * is asked only for a local one, as asking has it look at its disk.
 */
export function useLocalModelsFor(host: string, model: string | null | undefined, bridges: (host: string) => DesktopBridge = bridgeFor): readonly LocalModel[] | undefined {
  const isLocal = model?.startsWith(LOCAL_MODEL_PREFIX) === true
  const hosts = useMemo(() => (isLocal ? [host] : []), [host, isLocal])
  return useHostStates('localModels:status', hosts, bridges).get(host)?.models
}

/**
 * What the model pickers inside are given of one host: its local models, and
 * its programs' providers. A host that says nothing of local models, an older
 * one say, leaves the pickers without a Local section.
 */
export function HostLocalModels({ host, onSetUp, onConnect, children, bridges = bridgeFor }: HostLocalModelsProps): JSX.Element {
  const hosts = useMemo(() => [host], [host])
  const state = useHostStates('localModels:status', hosts, bridges).get(host)
  const providers = useMemo(
    () => ({
      // The host reads a program's list again where something changed, and
      // says so by `agents:changed`, which the list's owner hears.
      onOpen: () => void bridges(host).invoke('agents:list').catch(() => undefined),
      onConnect: onConnect ?? null
    }),
    [host, onConnect, bridges]
  )
  const local = useMemo(
    () =>
      state === undefined
        ? null
        : { state, onSetUp, onOpen: () => void bridges(host).invoke('localModels:look').catch(() => undefined) },
    [state, host, onSetUp, bridges]
  )
  return (
    <LocalModelsContext.Provider value={local}>
      <ModelProvidersContext.Provider value={providers}>{children}</ModelProvidersContext.Provider>
    </LocalModelsContext.Provider>
  )
}
