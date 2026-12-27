import { isHostId } from '../plugins/address'
import type { HostId } from '../runtime/types'

/** One DNS label, as an origin takes it, and one folder's name. */
const ARTIFACT_ID = /^[a-z0-9]{1,63}$/

/** An artifact's id is its host's word, and names an origin and a folder here. */
export const isArtifactId = (id: unknown): id is string => typeof id === 'string' && ARTIFACT_ID.test(id)

/** One origin for each artifact on each host, that no plugin has. Android's is under a name that never resolves (RFC 6761). */
export function artifactOrigin(os: 'android' | 'ios', host: HostId, artifact: string): string {
  if (!isHostId(host) || !isArtifactId(artifact)) throw new Error('No origin can be made of these names')
  return os === 'ios' ? `floti-plugin://${artifact}.${host}.artifact` : `https://${artifact}.${host}.floti-artifact.invalid`
}

/** Where a page's file is on its origin. */
export const addressOf = (origin: string, path: string): string => `${origin}/${path.split('/').map(encodeURIComponent).join('/')}`
