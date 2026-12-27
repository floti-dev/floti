import { useEffect, useState, type JSX, type ReactNode } from 'react'
import { paneId, type ArtifactVersion, type KeptArtifact } from '@floti/core/types'
import { artifactFrameUrl, ArtifactView, type ArtifactPage } from '@floti/ui'
import { artifactPageUrl, sameArtifact } from '../../../shared/artifacts/origin'
import { guardFocus } from './artifactFocus'
import { givePicture, PICTURE_SETTLE_MS } from './artifactPicture'
import { artifactRef, type AskRoute } from './artifacts'
import { bridgeFor, desktop } from './bridge'
import { readable } from './errors'

export interface ArtifactPaneProps {
  host: string
  artifact: string
  /** What the host's list says of it; undefined until the host has said. */
  kept: KeptArtifact | undefined
  /** The version picked, or null for the newest, whichever that becomes. */
  picked: number | null
  /** Why its host cannot be reached, or null. */
  away: string | null
  compact: boolean
  onPick: (version: number | null) => void
  routeOf: (version: ArtifactVersion | undefined) => AskRoute
  onAsk: (artifact: KeptArtifact, version: number, route: AskRoute, text: string, leave: () => void) => Promise<string | null>
  isPublic: boolean
  share?: ReactNode | undefined
}

/** An artifact read from the host that keeps it, wherever the window shows it. */
export function ArtifactPane({ host, artifact, kept, picked, away, compact, onPick, routeOf, onAsk, isPublic, share }: ArtifactPaneProps): JSX.Element {
  const [versions, setVersions] = useState<readonly ArtifactVersion[] | null>(null)
  const [read, setRead] = useState<{ of: string; page: ArtifactPage } | null>(null)
  const [attempt, setAttempt] = useState(0)
  const [asked, setAsked] = useState(0)
  const newest = kept?.version ?? null
  const version = picked ?? newest
  // The list tells of a new version and of a picture given; either reads the versions again,
  // as asking for changes does: a session it resumed is the one to ask from then on.
  const updated = kept?.updatedAt
  const drawn = kept?.picture

  useEffect(() => {
    if (newest === null || away !== null) return
    let live = true
    bridgeFor(host)
      .invoke('artifacts:versions', { artifact })
      // A failure is said by the page's own read, beside Try again.
      .then((list) => live && setVersions(list), () => undefined)
    return () => {
      live = false
    }
  }, [host, artifact, newest, updated, drawn, away, attempt, asked])

  const wanted = `${String(version)}/${String(attempt)}`
  useEffect(() => {
    if (version === null || away !== null) return
    let live = true
    const say = (page: ArtifactPage): void => {
      if (live) setRead({ of: wanted, page })
    }
    bridgeFor(host)
      .invoke('artifacts:files', { artifact, version })
      .then(
        ({ entry }) => say({ phase: 'ready', url: artifactPageUrl({ host, id: artifact, version, path: entry }) }),
        (error: unknown) => say({ phase: 'failed', problem: readable(error) })
      )
    return () => {
      live = false
    }
  }, [host, artifact, version, away, wanted])
  const frame = paneId(artifactRef(host, artifact))
  /** The version's page as its frame has it from when this was last on show: there without being read again. */
  const parked = version === null ? null : artifactFrameUrl(frame)
  const there = parked?.startsWith(artifactPageUrl({ host, id: artifact, version: version ?? 0, path: '' })) === true
  const has = read !== null && read.of === wanted ? read.page : there ? { phase: 'ready' as const, url: parked } : null
  // A picked version's page stays while its host is away: it is whole already. The newest is not known then.
  const page: ArtifactPage = has?.phase === 'ready' || away === null ? (has ?? { phase: 'loading' }) : { phase: 'failed', problem: away }

  const shown = versions?.find((each) => each.number === version)
  const undrawn = shown !== undefined && !shown.picture
  const [loaded, setLoaded] = useState<{ frame: HTMLIFrameElement; url: string } | null>(null)
  const url = page.phase === 'ready' ? page.url : null
  useEffect(() => {
    if (loaded === null || loaded.url !== url || version === null || !undrawn) return
    const timer = setTimeout(() => {
      givePicture(loaded.frame, { artifact, version }, { window: desktop, host: bridgeFor(host) }).catch(() => {
        // The tile keeps its words, and the next time the page is shown tries again.
      })
    }, PICTURE_SETTLE_MS)
    return () => clearTimeout(timer)
  }, [loaded, url, undrawn, host, artifact, version])

  useEffect(() => {
    const own = artifactPageUrl({ host, id: artifact, version: 1, path: '' })
    return guardFocus({
      isFrame: (element) => element instanceof HTMLIFrameElement && sameArtifact(element.src, own),
      pressedAgo: () => desktop.invoke('artifactView:pressedAgo')
    })
  }, [host, artifact])

  const route = routeOf(shown)
  return (
    <ArtifactView
      title={kept?.title ?? 'Artifact'}
      version={version}
      versions={versions}
      page={page}
      frame={frame}
      compact={compact}
      onVersion={(number) => onPick(number === newest ? null : number)}
      onRetry={() => setAttempt((before) => before + 1)}
      onLoaded={(frame) => setLoaded({ frame, url: frame.src })}
      asksWhom={route.label}
      onAsk={(text, leave) =>
        kept === undefined || version === null ? Promise.resolve('The artifact is not loaded yet.') : onAsk(kept, version, route, text, leave).finally(() => setAsked((before) => before + 1))
      }
      onDelete={() =>
        bridgeFor(host)
          .invoke('artifacts:delete', { artifact })
          .then(
            () => null,
            (error: unknown) => readable(error)
          )
      }
      isPublic={isPublic}
      share={share}
    />
  )
}
