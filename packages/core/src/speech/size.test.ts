import { expect, it } from 'vitest'
import { downloadedOf, downloadSize } from './size'

it('counts a download in MB, and a large one in GB', () => {
  expect(downloadSize(671_600_000)).toBe('672 MB')
  expect(downloadedOf(214_000_000, 672_000_000)).toBe('214 of 672 MB')
  expect(downloadSize(2_793_000_000)).toBe('2.8 GB')
  expect(downloadedOf(214_000_000, 2_793_000_000)).toBe('0.2 of 2.8 GB')
})
