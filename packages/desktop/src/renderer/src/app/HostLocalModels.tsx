import { useMemo, type JSX, type ReactNode } from 'react'
import { LocalModelsContext } from '@floti/ui'
import type { DesktopBridge } from '../../../shared/ipc'
import { bridgeFor } from './bridge'
import { useHostStates } from './useHostStates'

export interface HostLocalModelsProps {
  host: string
  /** Opens that host's Local models page; null where leaving would lose what is being edited. */
  onSetUp: (() => void) | null
  children: ReactNode
  bridges?: (host: string) => DesktopBridge
}

/**
 * The local models of one host for the model pickers inside. A host that says
 * nothing of them, an older one say, leaves the pickers without a Local section.
 */
export function HostLocalModels({ host, onSetUp, children, bridges = bridgeFor }: HostLocalModelsProps): JSX.Element {
  const hosts = useMemo(() => [host], [host])
  const state = useHostStates('localModels:status', hosts, bridges).get(host)
  return (
    <LocalModelsContext.Provider value={state === undefined ? null : { state, onSetUp }}>{children}</LocalModelsContext.Provider>
  )
}
