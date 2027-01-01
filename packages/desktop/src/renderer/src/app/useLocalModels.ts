import { useMemo, useState } from 'react'
import { LOCAL_HOST_KEY, type AppSettings } from '@floti/core/types'
import type { LocalModelsData } from '@floti/ui'
import type { DesktopBridge } from '../../../shared/ipc'
import { bridgeFor, desktop } from './bridge'
import { readable } from './errors'
import { useHostStates } from './useHostStates'

export interface LocalModelsDeps {
  /** The host Settings shows while it is on screen and reached, else null. */
  host: string | null
  /** That host's settings; null while they are not known. */
  settings: AppSettings | null
  /** Writes settings on a host; resolves with why it refused, or null. */
  write: (host: string, patch: Partial<AppSettings>) => Promise<string | null>
  bridges?: (host: string) => DesktopBridge
  /** This PC's folder picker. */
  chooseFolder?: (title: string) => Promise<string | null>
  /** This PC's file picker. */
  chooseFile?: (title: string) => Promise<string | null>
}

const NO_HOSTS: readonly string[] = []

const chooseOnThisPc = async (title: string): Promise<string | null> => (await desktop.invoke('path:chooseDirectory', { title })).path

const chooseFileOnThisPc = async (title: string): Promise<string | null> => (await desktop.invoke('path:chooseFile', { title, any: true })).path

/** Settings > Programs > Local models, wired; undefined while the host says nothing of local models. */
export function useLocalModels({ host, settings, write, bridges = bridgeFor, chooseFolder = chooseOnThisPc, chooseFile = chooseFileOnThisPc }: LocalModelsDeps): LocalModelsData | undefined {
  const states = useHostStates('localModels:status', useMemo(() => (host === null ? NO_HOSTS : [host]), [host]), bridges)
  const [problem, setProblem] = useState<{ host: string; why: string } | null>(null)
  const state = host === null ? undefined : states.get(host)
  if (host === null || state === undefined || settings === null) return undefined
  const bridge = bridges(host)
  const ask = (asked: () => Promise<unknown>): void => {
    setProblem(null)
    asked().catch((error: unknown) => setProblem({ host, why: readable(error) }))
  }
  return {
    state,
    values: settings,
    problem: problem?.host === host ? problem.why : null,
    onLook: () => ask(() => bridge.invoke('localModels:look')),
    onDownload: () => ask(() => bridge.invoke('localModels:download')),
    onStopDownload: () => ask(() => bridge.invoke('localModels:stopDownload')),
    onRemoveProgram: () => ask(() => bridge.invoke('localModels:removeProgram')),
    onUnload: (id) => ask(() => bridge.invoke('localModels:unload', { id })),
    onSetOptions: (id, options) => ask(() => bridge.invoke('localModels:setOptions', { id, options })),
    onChange: async (patch) => {
      setProblem(null)
      const refused = await write(host, patch)
      if (refused !== null) setProblem({ host, why: refused })
      return refused
    },
    onLocate: (path) => {
      setProblem(null)
      return write(host, { localModelProgram: path })
    },
    ...(host === LOCAL_HOST_KEY && { onChooseFolder: chooseFolder, onChooseFile: chooseFile })
  }
}
