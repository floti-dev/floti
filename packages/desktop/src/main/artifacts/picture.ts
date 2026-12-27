import type { BrowserWindow, Rectangle } from 'electron'

/** How wide a kept picture is: a tile's width on a dense screen. */
const WIDTH = 720
const QUALITY = 85

/** Whether `value` is a part of a window that can be captured. */
function isRect(value: unknown): value is Rectangle {
  if (typeof value !== 'object' || value === null) return false
  const { x, y, width, height } = value as Record<string, unknown>
  return (
    [x, y, width, height].every((each) => Number.isInteger(each) && (each as number) >= 0) &&
    (width as number) > 0 &&
    (height as number) > 0
  )
}

/** What the window shows in `rect`, as a JPEG no wider than a tile needs; null when it draws nothing now. */
export async function capturePart(win: BrowserWindow | null, rect: unknown): Promise<Uint8Array | null> {
  if (win === null || win.isDestroyed() || win.isMinimized() || !win.isVisible() || !isRect(rect)) return null
  const image = await win.webContents.capturePage(rect)
  if (image.isEmpty()) return null
  const sized = image.getSize().width > WIDTH ? image.resize({ width: WIDTH, quality: 'best' }) : image
  return new Uint8Array(sized.toJPEG(QUALITY))
}
