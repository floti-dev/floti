import { LOCAL_HOST_KEY } from '@floti/core/types'
import { expect, it } from 'vitest'
import { hostLabel } from '../plugins/origin'
import { artifactOriginOf, artifactPageUrl, sameArtifact } from './origin'

it('gives an artifact an origin per host, with its file under the version', () => {
  const here = artifactPageUrl({ host: LOCAL_HOST_KEY, id: 'ab12', version: 3, path: 'a page/index.html' })
  const there = artifactPageUrl({ host: 'Build Box', id: 'ab12', version: 3, path: 'index.html' })
  expect(here).toBe('floti-page://ab12/3/a%20page/index.html')
  expect(there).toBe(`floti-page://ab12.${hostLabel('Build Box')}/3/index.html`)
  expect(artifactOriginOf(here)).toEqual({ id: 'ab12', label: null })
  expect(artifactOriginOf(there)).toEqual({ id: 'ab12', label: hostLabel('Build Box') })
  expect(sameArtifact(here, 'floti-page://ab12/1/index.html')).toBe(true)
  expect(sameArtifact(here, there)).toBe(false)
  expect(sameArtifact(here, 'floti-page://cd34/3/index.html')).toBe(false)
})

it.each(['https://ab12/3/index.html', 'floti-plugin://ab12/index.html', 'about:blank', '', null])('%s is no artifact', (url) => {
  expect(artifactOriginOf(url)).toBeNull()
  expect(sameArtifact(url, url)).toBe(false)
})
