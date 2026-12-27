import { useCallback, useMemo, type JSX } from 'react'
import { LOCAL_HOST_KEY, paneId, type KeptArtifact, type SharesStatus } from '@floti/core/types'
import { ArtifactGrid, type GridArtifact } from '@floti/ui'
import { isPublic } from './ArtifactShare'
import { artifactRef } from './artifacts'
import { useArtifactPictures } from './useArtifactPictures'

export interface ArtifactsPaneProps {
  /** What each host keeps; one that does not say has no entry. */
  kept: ReadonlyMap<string, readonly KeptArtifact[]>
  /** The hosts this window follows whose artifacts could not be read, by name. */
  unknownOn: readonly string[]
  hostName: (host: string) => string
  /** What each host shares; one that does not say has no entry. */
  shares: ReadonlyMap<string, SharesStatus>
  onOpen: (host: string, artifact: string) => void
}

/** Every host's artifacts in one grid, with their pictures as they come into view. */
export function ArtifactsPane({ kept, unknownOn, hostName, shares, onOpen }: ArtifactsPaneProps): JSX.Element {
  const { pictureOf, want } = useArtifactPictures()
  const rows = useMemo(
    () =>
      new Map(
        [...kept].flatMap(([host, artifacts]) =>
          artifacts.map((artifact) => [paneId(artifactRef(host, artifact.id)), { host, artifact }] as const)
        )
      ),
    [kept]
  )
  const tiles = useMemo(
    () =>
      [...rows].map(
        ([key, { host, artifact }]): GridArtifact => ({
          key,
          artifact,
          host: host === LOCAL_HOST_KEY ? null : hostName(host),
          picture: artifact.picture ? pictureOf(host, artifact.id, artifact.version) : null,
          isPublic: isPublic(shares.get(host), artifact.id)
        })
      ),
    [rows, pictureOf, hostName, shares]
  )
  const onShown = useCallback(
    (key: string) => {
      const row = rows.get(key)
      if (row !== undefined) want(row.host, row.artifact.id, row.artifact.version)
    },
    [rows, want]
  )
  return (
    <ArtifactGrid
      artifacts={kept.size === 0 ? null : tiles}
      unknownOn={unknownOn}
      onShown={onShown}
      onOpen={(key) => {
        const row = rows.get(key)
        if (row !== undefined) onOpen(row.host, row.artifact.id)
      }}
    />
  )
}
