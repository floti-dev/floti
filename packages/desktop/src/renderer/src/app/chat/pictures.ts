import { Cell, Loader, Preparing, thumbMost, type Attachment, type Clock, type LoaderPorts, type Most, type Size } from '@floti/core/chat'
import type { DrawnPicture } from '@floti/ui'

/** The longest side of a picture that is sent. A larger one is made smaller for the agent anyway. */
const LONGEST = 2_000
/** The most bytes the host takes of one. */
const MOST_BYTES = 10 * 1024 * 1024
/** What it takes as it is. Anything else the window can read is made a PNG. */
const TAKEN = ['image/png', 'image/jpeg', 'image/gif', 'image/webp']

/** What draws pictures: the window's own canvas, which no test has. */
export interface Canvas {
  /** The size of a picture, or a rejection for bytes that are none. */
  measure(bytes: Blob): Promise<Size>
  /** The picture drawn `size` large, as a file of `type`. */
  draw(bytes: Blob, size: Size, type: string): Promise<Blob>
}

const opened = async <T>(bytes: Blob, look: (picture: ImageBitmap) => T | Promise<T>): Promise<T> => {
  const picture = await createImageBitmap(bytes)
  try {
    return await look(picture)
  } finally {
    picture.close()
  }
}

export const windowCanvas: Canvas = {
  measure: (bytes) => opened(bytes, ({ width, height }) => ({ width, height })),
  draw: (bytes, { width, height }, type) =>
    opened(bytes, (picture) => {
      const canvas = new OffscreenCanvas(width, height)
      const context = canvas.getContext('2d')
      if (context === null) throw new Error('The window has no canvas.')
      context.imageSmoothingQuality = 'high'
      context.drawImage(picture, 0, 0, width, height)
      return canvas.convertToBlob({ type, quality: 0.9 })
    })
}

/** `size` made smaller, where it must be, to be within `most`. */
export function within({ width, height }: Size, most: Most): Size {
  const scale = Math.min(1, most.width / width, most.height / height, Math.sqrt(most.pixels / (width * height)))
  return { width: Math.max(1, Math.round(width * scale)), height: Math.max(1, Math.round(height * scale)) }
}

/** The page draws pictures from `data:` addresses alone: its policy lets in no other. */
const asAddress = (bytes: Blob): Promise<string> =>
  new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(reader.result as string)
    reader.onerror = () => reject(reader.error ?? new Error('The picture could not be read.'))
    reader.readAsDataURL(bytes)
  })

/** Makes a picture ready to be drawn. One larger than `most` is drawn again smaller, so that a chat of screenshots stays light. */
export async function decode(canvas: Canvas, bytes: Blob, most: Most): Promise<DrawnPicture> {
  const size = await canvas.measure(bytes)
  const small = within(size, most)
  const url = await asAddress(small.width === size.width ? bytes : await canvas.draw(bytes, small, 'image/webp'))
  // Its memory is the address's, which goes with it.
  return { ...small, url, release: () => {} }
}

/** What is sent of a picture: as it is where the host takes it so, or else drawn again. */
export async function prepare(canvas: Canvas, file: Blob): Promise<Uint8Array> {
  const size = await canvas.measure(file)
  const fits = Math.max(size.width, size.height) <= LONGEST && file.size <= MOST_BYTES
  const small = within(size, { width: LONGEST, height: LONGEST, pixels: LONGEST * LONGEST })
  const ready = fits && TAKEN.includes(file.type) ? file : await canvas.draw(file, small, file.type === 'image/jpeg' ? 'image/jpeg' : 'image/png')
  if (ready.size > MOST_BYTES) throw new Error('The picture is too large.')
  return new Uint8Array(await ready.arrayBuffer())
}

export const loaderOf = (canvas: Canvas, ports: Omit<LoaderPorts<DrawnPicture, PictureName>, 'decode' | 'nameOf'>): Loader<DrawnPicture, PictureName> =>
  new Loader({ ...ports, nameOf: ({ blockId, index }) => JSON.stringify([blockId, index]), decode: (bytes, most) => decode(canvas, new Blob([new Uint8Array(bytes)]), most) })

/** One picture of a session's conversation. */
export interface PictureName {
  readonly blockId: string
  readonly index: number
}

let made = 0

/** Makes pictures the user adds ready, one at a time. */
export function attaching(canvas: Canvas, clock: Clock): (file: File) => Attachment {
  const preparing = new Preparing<File>({ prepare: (file) => prepare(canvas, file), discard: () => {}, clock })
  return (file) => {
    const thumb = new Cell<DrawnPicture | null>(null)
    const prepared = preparing.begin(file)
    void prepared.ready
      .then((body) => body && decode(canvas, new Blob([new Uint8Array(body)]), thumbMost({}, 2)))
      // It is sent all the same.
      .then((picture) => thumb.set(picture), () => {})
    return Object.assign(prepared, { key: `picture ${String(++made)}`, thumb })
  }
}
