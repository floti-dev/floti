import { createContext, type ReactNode, use } from 'react'
import { useStore } from '../hosts'
import { Cell } from '../runtime/store'
import type { HostId } from '../runtime/types'
import type { SharesState } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { ArtifactList, Artifacts, HostArtifacts } from './artifacts'

const ArtifactsContext = createContext<Artifacts | null>(null)

/** Gives what is in it the artifacts of the app's hosts. */
export function ArtifactsProvider({ artifacts, children }: { artifacts: Artifacts; children: ReactNode }) {
  return <ArtifactsContext value={artifacts}>{children}</ArtifactsContext>
}

function useArtifacts(): Artifacts {
  const artifacts = use(ArtifactsContext)
  if (!artifacts) throw new Error('useArtifacts is called outside ArtifactsProvider')
  return artifacts
}

/** Every host's artifacts with its list, in the order of the hosts. */
export function useAllArtifacts(): readonly { readonly of: HostArtifacts; readonly list: ArtifactList }[] {
  const artifacts = useArtifacts()
  const lists = useStore(artifacts.lists)
  return useStore(artifacts.hosts).map((of, index) => ({ of, list: lists[index] ?? of.list.get() }))
}

/** One host's artifacts, or null for one the user has removed. */
export function useHostArtifacts(id: HostId): HostArtifacts | null {
  const artifacts = useArtifacts()
  useStore(artifacts.hosts)
  return artifacts.get(id)
}

const NO_LIST = new Cell<ArtifactList>({ artifacts: null, current: false, tooOld: false })

const NO_SHARES = new Cell<SharesState | null>(null)

/** What an artifact's host shares. */
export const useArtifactShares = (of: HostArtifacts | null): SharesState | null => useStore(of?.shares ?? NO_SHARES)

export const useArtifactList = (of: HostArtifacts | null): ArtifactList => useStore(of?.list ?? NO_LIST)
