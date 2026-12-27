import type { WebContents } from 'electron'
import { expect, it, vi } from 'vitest'
import { artifactPageUrl } from '../../shared/artifacts/origin'
import { scrollFrame } from './scroll'

const URL_OF = artifactPageUrl({ host: 'local', id: '1', version: 2, path: 'index.html' })

const windowWith = (url: string, answer: unknown) => {
  const executeJavaScript = vi.fn((_: string) => Promise.resolve(answer))
  return { executeJavaScript, window: { mainFrame: { framesInSubtree: [{ url, executeJavaScript }] } } as unknown as Pick<WebContents, 'mainFrame'> }
}

it('reads where a page is scrolled to, whichever window it is in, and takes nothing else it says', async () => {
  const other = windowWith('about:blank', [])
  const its = windowWith(`${URL_OF}#part`, [{ at: 3, top: 400, left: 0, more: 'x' }, { at: 'a', top: 1, left: 1 }, null])
  await expect(scrollFrame([other.window, its.window], { url: URL_OF })).resolves.toEqual([{ at: 3, top: 400, left: 0 }])
  expect(other.executeJavaScript).not.toHaveBeenCalled()
})

it('puts it there with numbers only', async () => {
  const { executeJavaScript, window } = windowWith(URL_OF, undefined)
  const to = [{ at: 3, top: 400, left: 0 }, { at: 1, top: 'alert(1)', left: 0 }] as never
  await expect(scrollFrame([window], { url: URL_OF, to })).resolves.toEqual([{ at: 3, top: 400, left: 0 }])
  expect(executeJavaScript.mock.calls[0]![0]).not.toContain('alert')
})

it('runs nothing in a page that is no artifact, and says so of one that is gone', async () => {
  const { executeJavaScript, window } = windowWith('https://example.com/', [])
  await expect(scrollFrame([window], { url: 'https://example.com/' })).resolves.toBeNull()
  await expect(scrollFrame([window], { url: URL_OF })).resolves.toBeNull()
  expect(executeJavaScript).not.toHaveBeenCalled()
})

it('has a plugin’s page say it by itself, in every frame at that address, and never reads one', async () => {
  const url = 'floti-plugin://notes/view.html'
  const [one, two] = [windowWith(url, undefined), windowWith(url, undefined)]
  await expect(scrollFrame([one.window, two.window], { url, follow: true })).resolves.toEqual([])
  for (const { executeJavaScript } of [one, two]) expect(executeJavaScript).toHaveBeenCalledOnce()
  await expect(scrollFrame([one.window], { url })).resolves.toBeNull()
  await expect(scrollFrame([one.window], { url: 'https://example.com/', follow: true })).resolves.toBeNull()
})
