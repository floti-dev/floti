import { overlayOpen, windowOf } from '@floti/ui'
import type { DesktopBridge } from '../../../shared/ipc'
import { panelWindowName } from './panels/flotiWindows'

/** A page draws its charts and settles after it has loaded. */
export const PICTURE_SETTLE_MS = 1200
/** A tile's shape, and the least of a page worth showing as one. */
const SHAPE = 7 / 5
const LEAST_WIDTH = 320

/** The part of the window a frame's picture is of: its top left, in a tile's shape. Null when too little of it shows. */
export function picturePart(rect: Pick<DOMRect, 'left' | 'top' | 'width' | 'height'>): { x: number; y: number; width: number; height: number } | null {
  // The tile's own shape whichever way the frame is long, so the tile crops nothing: a page starts at its top left.
  const width = Math.min(Math.floor(rect.width), Math.round(rect.height * SHAPE))
  const height = Math.min(Math.floor(rect.height), Math.round(width / SHAPE))
  if (width < LEAST_WIDTH || height < LEAST_WIDTH / SHAPE) return null
  return { x: Math.ceil(rect.left), y: Math.ceil(rect.top), width, height }
}

/** Whether a notice stands over the part. */
function noticeOver(document: Document, part: NonNullable<ReturnType<typeof picturePart>>): boolean {
  const notice = document.querySelector('[data-attention-stack]')?.getBoundingClientRect()
  return (
    notice !== undefined &&
    notice.left < part.x + part.width &&
    notice.right > part.x &&
    notice.top < part.y + part.height &&
    notice.bottom > part.y
  )
}

/**
 * Takes a version's picture from the frame showing it and gives it to the
 * host, which keeps the first it gets. Nothing is taken while something is
 * drawn over the page: the picture is of the window.
 */
export async function givePicture(
  frame: HTMLIFrameElement,
  at: { artifact: string; version: number },
  { window, host }: { window: DesktopBridge; host: DesktopBridge }
): Promise<void> {
  const part = picturePart(frame.getBoundingClientRect())
  if (part === null) return
  const clear = (): boolean =>
    frame.isConnected && !overlayOpen(windowOf(frame)) && !frame.ownerDocument.hidden && !noticeOver(frame.ownerDocument, part)
  if (!clear()) return
  const apart = panelWindowName(frame.ownerDocument.defaultView)
  const draw = await window.invoke('artifactView:capture', apart === undefined ? part : { ...part, window: apart })
  if (draw === null || !clear()) return
  // A pane moved or resized meanwhile left another part of the window there.
  const now = picturePart(frame.getBoundingClientRect())
  if (now === null || now.x !== part.x || now.y !== part.y || now.width !== part.width || now.height !== part.height) return
  await host.invoke('artifacts:picture', { ...at, draw })
}
