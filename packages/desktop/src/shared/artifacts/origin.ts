import { LOCAL_HOST_KEY } from '@floti/core/types'
import { ARTIFACT_PAGE_SCHEME } from '../ipc'
import { hostLabel, parseLabelled } from '../plugins/origin'

/**
 * Where a page an agent published is shown: one origin per host and artifact,
 * `floti-page://<id>/<version>/<file>` for this PC's and
 * `floti-page://<id>.<label>/…` for another host's, with the labels a plugin's
 * pages have. Two artifacts are two origins, so `'self'` in the policy a page
 * is served with is its own files and no other artifact's.
 */

/** The artifact an origin names, and the label of the host it is on, or null for this PC. */
export interface ArtifactOrigin {
  id: string
  label: string | null
}

const PREFIX = `${ARTIFACT_PAGE_SCHEME}://`

/** The address of the file `path` of an artifact's version. */
export function artifactPageUrl(at: { host: string; id: string; version: number; path: string }): string {
  const origin = at.host === LOCAL_HOST_KEY ? at.id : `${at.id}.${hostLabel(at.host)}`
  const path = at.path.split('/').map(encodeURIComponent).join('/')
  return `${PREFIX}${origin}/${String(at.version)}/${path}`
}

/** The artifact a URL on the scheme is of; null for any other URL. */
export function artifactOriginOf(url: string | null | undefined): ArtifactOrigin | null {
  const parsed = parseLabelled(PREFIX, url)
  return parsed === null ? null : { id: parsed.name, label: parsed.label }
}

/** Whether two URLs are pages of one artifact on one host. */
export function sameArtifact(a: string | null | undefined, b: string | null | undefined): boolean {
  const [one, other] = [artifactOriginOf(a), artifactOriginOf(b)]
  return one !== null && other !== null && one.id === other.id && one.label === other.label
}
