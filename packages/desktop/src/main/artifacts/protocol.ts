import { protocol } from 'electron'
import { artifactOriginOf } from '../../shared/artifacts/origin'
import { ARTIFACT_PAGE_SCHEME } from '../../shared/ipc'
import type { ArtifactPages } from '../host/artifact-pages'

/**
 * `floti-page://a<artifact>[.<host's label>]/<version>/<file>`: the pages agents
 * published, from the host that keeps them and under the headers that host
 * sends with the version. Nothing is added to a page and no policy is written
 * here, so the desktop, the phone and a shared link show it under the same one.
 */

const said = (status: number, text: string): Response =>
  new Response(text, { status, headers: { 'content-type': 'text/plain; charset=utf-8' } })

/** Answers one request from the host its origin names: null for one this device has not added. */
export async function serveArtifactPage(
  requestUrl: string,
  pagesOf: (label: string | null) => ArtifactPages | null
): Promise<Response> {
  const origin = artifactOriginOf(requestUrl)
  if (origin === null) return said(400, 'Bad request')
  let version: number
  let path: string
  try {
    const [number = '', ...parts] = new URL(requestUrl).pathname.slice(1).split('/').map(decodeURIComponent)
    if (!/^[1-9]\d{0,8}$/.test(number)) return said(404, 'Not found')
    version = Number(number)
    path = parts.join('/')
  } catch {
    return said(400, 'Bad request')
  }
  const pages = pagesOf(origin.label)
  if (pages === null) return said(404, 'Not found')
  try {
    const { status, contentType, body, headers } = await pages.file(origin.id, version, path)
    if (status !== 200) return said(status, 'Not found')
    return new Response(new Uint8Array(body), {
      status,
      headers: { ...headers, 'content-type': contentType, 'x-content-type-options': 'nosniff', 'cache-control': 'no-store' }
    })
  } catch (error) {
    return said(503, error instanceof Error ? error.message : String(error))
  }
}

export function registerArtifactPages(pagesOf: (label: string | null) => ArtifactPages | null): void {
  protocol.handle(ARTIFACT_PAGE_SCHEME, (request) => serveArtifactPage(request.url, pagesOf))
}
