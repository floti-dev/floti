import type { Size } from './box'

/** How a picture is drawn: this many times as large, its middle moved this far from the page's. */
export type Place = {
  readonly scale: number
  readonly x: number
  readonly y: number
}

export const WHOLE: Place = { scale: 1, x: 0, y: 0 }
export const MOST_SCALE = 6
/** What a double tap makes of one that is shown whole, at least. */
const CLOSER = 2.5

/** `place` with no more of the page left bare than the picture's shape leaves. */
export function held({ scale, x, y }: Place, shown: Size, page: Size): Place {
  'worklet'
  const to = Math.min(MOST_SCALE, Math.max(1, scale))
  const reach = (picture: number, room: number) => Math.max(0, (picture * to - room) / 2)
  const within = (value: number, most: number) => Math.min(most, Math.max(-most, value))
  return { scale: to, x: within(x, reach(shown.width, page.width)), y: within(y, reach(shown.height, page.height)) }
}

/** `place` at another scale, what is under `at` staying there. `at` is from the page's middle. */
export function zoomed({ scale, x, y }: Place, to: number, at: { readonly x: number; readonly y: number }): Place {
  'worklet'
  const by = to / scale
  return { scale: to, x: at.x - (at.x - x) * by, y: at.y - (at.y - y) * by }
}

/** Where a double tap at `at` leads: closer, so that one long and narrow fills the page's width, or back to the whole. */
export function toggled(place: Place, at: { readonly x: number; readonly y: number }, shown: Size, page: Size): Place {
  'worklet'
  if (place.scale > 1.05) return { scale: 1, x: 0, y: 0 }
  const to = Math.min(MOST_SCALE, Math.max(CLOSER, page.width / shown.width))
  return held(zoomed(place, to, at), shown, page)
}
