import { useHostArtifacts } from '../artifacts'
import { ArtifactPageParts } from '../artifacts/ArtifactScreen'
import { changeOf, draftWith } from '../artifacts/list'
import type { Host, HostRuntime, HostState } from '../runtime/types'
import { outboxOf } from './chat/outboxes'
import type { GoTo } from './goTo'
import { type ArtifactPanel, nameOf, type Panel, placeOf, sessionKey } from './panels'
import { StripFoot } from './Strip'

interface ArtifactPageProps {
  runtime: HostRuntime
  host: Host
  state: HostState
  panel: ArtifactPanel
  panels: readonly Panel[]
  goTo: GoTo
  /** Where it is one of the pages. */
  page: { sessionId: number | null; group?: string | undefined }
  /** The one chosen, or the newest. */
  version: number | undefined
  /** Whether the user is looking at it, with no page over it. */
  showing: boolean
}

/** An artifact among the pages of the session that made it. */
export function ArtifactPage({ runtime, host, state, panel, panels, goTo, page, version, showing }: ArtifactPageProps) {
  const of = useHostArtifacts(host.id)
  const { artifact, maker, key } = panel
  const askForChanges = maker && (() => {
    const outbox = outboxOf(runtime, maker.id)
    outbox.write(draftWith(outbox.view.get().draft, changeOf(artifact)))
    goTo(sessionKey(maker.id))
  })
  return (
    <>
      {of && (
        <ArtifactPageParts
          of={of}
          host={host}
          state={state}
          artifact={artifact.id}
          title={nameOf(panel)}
          detail={placeOf(panel)}
          shown={version ?? artifact.version}
          gone={false}
          onVersions={(shown) => ({ hostId: host.id, artifact: artifact.id, shown, page: { ...page, panel: key } })}
          onAskForChanges={askForChanges}
        />
      )}
      <StripFoot strip={{ host: runtime, panels, on: key, tasks: [], goTo }} showing={showing} />
    </>
  )
}
