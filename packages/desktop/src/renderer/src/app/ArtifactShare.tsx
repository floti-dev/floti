import type { JSX } from 'react'
import type { ArtifactShare as Links, KeptArtifact, SessionRecord, SharesStatus } from '@floti/core/types'
import { ArtifactSharing, type ArtifactSharingProps } from '@floti/ui'
import { bridgeFor } from './bridge'
import { readable } from './errors'
import { isMadeBy } from './sessionOwners'

/** The links of an artifact, or undefined while it has none. */
export const linksOf = (status: SharesStatus | undefined, artifact: string): Links | undefined =>
  status?.artifacts.find((each) => each.artifact === artifact)

/** Whether an artifact is public, also while its link is not up: its host makes it again. */
export const isPublic = (status: SharesStatus | undefined, artifact: string): boolean =>
  (linksOf(status, artifact)?.public?.phase ?? 'private') !== 'private'

/** The public artifacts a session made, by their titles. */
export const publicTitles = (
  status: SharesStatus | undefined,
  kept: readonly KeptArtifact[] | undefined,
  session: Pick<SessionRecord, 'id' | 'thread'>
): readonly string[] => (kept ?? []).filter((each) => isMadeBy(each, session) && isPublic(status, each.id)).map(({ title }) => title)

export interface ArtifactShareProps extends Pick<ArtifactSharingProps, 'title' | 'onOpen' | 'onCopy' | 'onSettings'> {
  host: string
  artifact: string
  /** What its host shares; undefined while it does not say. */
  status: SharesStatus | undefined
}

/** An artifact's Share, asked of the host that keeps it. Nothing while that host does not say what it shares. */
export function ArtifactShare({ host, artifact, status, ...rest }: ArtifactShareProps): JSX.Element | null {
  if (status === undefined) return null
  return (
    <ArtifactSharing
      {...rest}
      on={status.on}
      problem={status.problem}
      share={linksOf(status, artifact)}
      onShare={(share, isPublic) =>
        bridgeFor(host)
          .invoke('artifacts:share', { artifact, share, public: isPublic })
          .then(() => null, readable)
      }
    />
  )
}
