import { artifactOriginOf } from '../../../../shared/artifacts/origin'
import { desktop } from '../bridge'

/**
 * Notes where the artifacts' pages in `within` are scrolled to, and puts each
 * back there once it has loaded again: no frame keeps its page from one window
 * to another.
 */
export async function keepFrameScroll(within: Element): Promise<void> {
  const frames = [...within.querySelectorAll('iframe')].filter(({ src }) => artifactOriginOf(src) !== null)
  await Promise.all(
    frames.map(async (frame) => {
      const url = frame.src
      const to = await desktop.invoke('artifactView:scroll', { url }).catch(() => null)
      if (to === null || to.length === 0) return
      frame.addEventListener('load', () => void desktop.invoke('artifactView:scroll', { url, to }).catch(() => null), { once: true })
    })
  )
}
