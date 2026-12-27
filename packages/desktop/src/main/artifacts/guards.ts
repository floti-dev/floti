import type { WebContents, WebFrameMain } from 'electron'
import { artifactOriginOf, sameArtifact } from '../../shared/artifacts/origin'

/**
 * A frame showing an agent's page stays on that artifact.
 *
 * The page's policy closes its network, but no policy stops a page from
 * navigating itself, and an address can carry what the page holds. So a frame on an
 * artifact may move between that artifact's own files and nowhere else, and
 * only Floti's window puts one there. The frame is sandboxed and its origin is
 * opaque, so it is judged by its address.
 */
export interface ArtifactNavigation {
  target: string
  /** The address the frame is on now, or null when it could not be read. */
  current: string | null
  /** The top of the page started it. */
  byTop: boolean
  /** The page is one of Floti's own windows. */
  window: boolean
}

export function artifactNavigationAllowed({ target, current, byTop, window }: ArtifactNavigation): boolean {
  if (artifactOriginOf(target) === null && artifactOriginOf(current) === null) return true
  if (!window) return false
  return byTop || sameArtifact(target, current)
}

/** Reads a frame that may be gone. */
function read<T>(frame: () => T): T | null {
  try {
    return frame()
  } catch {
    return null
  }
}

/**
 * Armed on every web contents, in `index.ts`. `drawsWindows` says whether a
 * frame is the top of Floti's window, which also draws the panels' windows.
 */
export function guardArtifactFrames(
  contents: WebContents,
  isWindow: (contentsId: number) => boolean,
  drawsWindows: (frame: WebFrameMain) => boolean = () => false
): void {
  contents.on('will-frame-navigate', (details) => {
    if (details.isMainFrame) return
    const initiator: WebFrameMain | null = details.initiator ?? null
    const allowed = artifactNavigationAllowed({
      target: details.url,
      current: read(() => details.frame?.url ?? null),
      byTop: initiator !== null && read(() => initiator === contents.mainFrame || drawsWindows(initiator)) === true,
      window: isWindow(contents.id)
    })
    if (!allowed) details.preventDefault()
  })
}
