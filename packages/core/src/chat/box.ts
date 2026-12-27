/** A width and a height, in dp or in pixels. */
export interface Size {
  readonly width: number
  readonly height: number
}

/** How high a thumbnail is, and how wide one of a size that is not known. */
export const THUMB = 132
const NARROWEST = 56
const WIDEST = 240

/** The box of a thumbnail, from the pixels its record tells, so that it is there before the picture is. */
export function boxOf({ width, height }: { readonly width?: number | undefined; readonly height?: number | undefined }): Size {
  if (!width || !height) return { width: THUMB, height: THUMB }
  return { width: Math.round(Math.min(WIDEST, Math.max(NARROWEST, (THUMB * width) / height))), height: THUMB }
}

/** As much of it as is decoded: at most this size, and this many pixels in all. */
export interface Most extends Size {
  readonly pixels: number
}

/** What a thumbnail is decoded for: enough to fill its box from edge to edge, at `density` pixels to a dp. */
export function thumbMost({ width, height }: { readonly width?: number | undefined; readonly height?: number | undefined }, density: number): Most {
  const box = boxOf({ width, height })
  const room = Math.round(box.width * box.height * density * density)
  // One of an unknown shape, or a very long one, is cut, and so has more to it than its box shows.
  if (!width || !height) return { width: LONGEST_SIDE, height: LONGEST_SIDE, pixels: 2 * room }
  const scale = Math.max((box.width * density) / width, (box.height * density) / height)
  return { width: Math.min(LONGEST_SIDE, Math.ceil(width * scale)), height: Math.min(LONGEST_SIDE, Math.ceil(height * scale)), pixels: 3 * room }
}

/** The longest side the phone can draw. */
const LONGEST_SIDE = 8_192

/** What a picture is decoded for on a page of its own: enough to read a long screenshot zoomed in. */
export const PAGE_MOST: Most = { width: LONGEST_SIDE, height: LONGEST_SIDE, pixels: 8_000_000 }

/** `picture` as large as it is whole within `room`. */
export function fitted(picture: Size, room: Size): Size {
  const scale = Math.min(room.width / picture.width, room.height / picture.height)
  return { width: picture.width * scale, height: picture.height * scale }
}

/** Which of boxes side by side, `widths` wide, are in the part of them that is seen. */
export function inSight(widths: readonly number[], gap: number, from: number, width: number): readonly boolean[] {
  let left = 0
  return widths.map((each) => {
    const seen = left < from + width && left + each > from
    left += each + gap
    return seen
  })
}
