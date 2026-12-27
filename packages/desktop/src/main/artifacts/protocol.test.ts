import { expect, it, vi } from 'vitest'
import type { ArtifactPages } from '../host/artifact-pages'

vi.mock('electron', async () => (await import('../../../test/electron')).electronFake())
const { serveArtifactPage } = await import('./protocol')

const POLICY = "default-src 'none'; script-src 'self' 'unsafe-inline'"

/** One host with artifact ab12, whose only file is index.html, and what it was asked for. */
function host(): ArtifactPages & { asked: unknown[][] } {
  const asked: unknown[][] = []
  return {
    asked,
    file: (...at) => {
      asked.push(at)
      if (at[0] !== 'ab12') return Promise.reject(new Error('That artifact is not here.'))
      const found = at[2] === 'a page/index.html'
      return Promise.resolve({
        status: found ? 200 : 404,
        contentType: 'text/html; charset=utf-8',
        body: new TextEncoder().encode(found ? '<h1>Hi</h1>' : ''),
        headers: { 'content-security-policy': POLICY }
      })
    }
  }
}

it('answers a version’s file from the host its origin names, under the headers that host sends', async () => {
  const here = host()
  const there = host()
  const pagesOf = (label: string | null): ArtifactPages | null => (label === null ? here : label === 'build-box' ? there : null)
  const response = await serveArtifactPage('floti-page://aab12.build-box/3/a%20page/index.html?q=1', pagesOf)
  expect(response.status).toBe(200)
  expect(await response.text()).toBe('<h1>Hi</h1>')
  expect(response.headers.get('content-security-policy')).toBe(POLICY)
  expect(response.headers.get('content-type')).toBe('text/html; charset=utf-8')
  expect(response.headers.get('x-content-type-options')).toBe('nosniff')
  expect(there.asked).toEqual([['ab12', 3, 'a page/index.html']])
  expect(here.asked).toEqual([])
})

it.each([
  ['a file the version has not', 'floti-page://aab12/3/other.html', 404],
  ['an address with no version', 'floti-page://aab12/index.html', 404],
  ['a host this device has not added', 'floti-page://aab12.lab/3/index.html', 404],
  ['a path that does not decode', 'floti-page://aab12/3/%E0%A4', 400],
  ['another scheme', 'https://ab12/3/index.html', 400],
  ['an artifact its host cannot read', 'floti-page://agone/3/index.html', 503]
])('refuses %s', async (_, url, status) => {
  const response = await serveArtifactPage(url, (label) => (label === null ? host() : null))
  expect(response.status).toBe(status)
  expect(response.headers.get('content-type')).toBe('text/plain; charset=utf-8')
})
