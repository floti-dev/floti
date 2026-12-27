import { LOCAL_HOST_KEY } from '@floti/core/types'
import { expect, it } from 'vitest'
import { hostLabel } from '../plugins/origin'
import { artifactOriginOf, artifactPageUrl, sameArtifact } from './origin'

it('gives an artifact an origin per host, with its file under the version', () => {
  const here = artifactPageUrl({ host: LOCAL_HOST_KEY, id: 'ab12', version: 3, path: 'a page/index.html' })
  const there = artifactPageUrl({ host: 'Build Box', id: 'ab12', version: 3, path: 'index.html' })
  expect(here).toBe('floti-page://aab12/3/a%20page/index.html')
  expect(there).toBe(`floti-page://aab12.${hostLabel('Build Box')}/3/index.html`)
  expect(artifactOriginOf(here)).toEqual({ id: 'ab12', label: null })
  expect(artifactOriginOf(there)).toEqual({ id: 'ab12', label: hostLabel('Build Box') })
  expect(sameArtifact(here, 'floti-page://aab12/1/index.html')).toBe(true)
  expect(sameArtifact(here, there)).toBe(false)
  expect(sameArtifact(here, 'floti-page://acd34/3/index.html')).toBe(false)
})

it('starts an origin with a letter, as an id of digits alone would be read as an IPv4 address', () => {
  const url = artifactPageUrl({ host: LOCAL_HOST_KEY, id: '1234567890', version: 1, path: 'index.html' })
  // On a scheme it knows, Node reads a host of digits as Chromium does.
  expect(new URL('http://1234567890/').hostname).toBe('73.150.2.210')
  expect(new URL(url.replace('floti-page:', 'http:')).hostname).toBe('a1234567890')
  expect(artifactOriginOf(url)).toEqual({ id: '1234567890', label: null })
  expect(artifactOriginOf('floti-page://1234567890/1/index.html')).toBeNull()
})

it.each(['https://ab12/3/index.html', 'floti-plugin://ab12/index.html', 'about:blank', '', null])('%s is no artifact', (url) => {
  expect(artifactOriginOf(url)).toBeNull()
  expect(sameArtifact(url, url)).toBe(false)
})
