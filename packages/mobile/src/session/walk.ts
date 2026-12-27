/**
 * Which page is on show and which are mounted. Each mounted page has a slot in
 * an endless row, so one that comes or goes beside the page on show moves
 * nothing the user sees, and a page from further off slides in as the next does.
 */
export interface Place {
  readonly key: string
  readonly slot: number
}

export interface Walk {
  /** The page on show. */
  readonly on: string
  /** Its slot, which the row rests at. */
  readonly slot: number
  readonly keys: readonly string[]
  /** The mounted pages: the one on show and one on each side, and one more while the row moves. */
  readonly places: readonly Place[]
  /** Whether the row rests. */
  readonly rests: boolean
}

export const begin = (keys: readonly string[], on: string): Walk => resting(keys, on, 0)

/** Brings `walk` to `on` among `keys`: the same walk where nothing changed. */
export function follow(walk: Walk, keys: readonly string[], on: string): Walk {
  if (on !== walk.on) return goTo(walk, keys, on)
  if (keys.length === walk.keys.length && keys.every((key, index) => key === walk.keys[index])) return walk
  return walk.rests ? resting(keys, on, walk.slot) : { ...walk, keys }
}

function goTo(walk: Walk, keys: readonly string[], on: string): Walk {
  const from = [keys, walk.keys].map((each) => each.indexOf(walk.on)).find((index) => index >= 0) ?? 0
  const slot = walk.slot + (keys.indexOf(on) < from ? -1 : 1)
  const others = walk.places.filter((place) => place.key !== on && place.slot !== slot)
  return { on, slot, keys, places: [...others, { key: on, slot }], rests: false }
}

/** The row has come to rest. */
export const settle = (walk: Walk): Walk => (walk.rests ? walk : resting(walk.keys, walk.on, walk.slot))

function resting(keys: readonly string[], on: string, slot: number): Walk {
  const at = keys.indexOf(on)
  const places = [-1, 0, 1].flatMap((by) => {
    const key = by === 0 ? on : at < 0 ? undefined : keys[at + by]
    return key === undefined ? [] : [{ key, slot: slot + by }]
  })
  return { on, slot, keys, places, rests: true }
}

/** The page beside the one on show, or null where the row ends. */
export function beside({ keys, on }: Walk, by: -1 | 1): string | null {
  const at = keys.indexOf(on)
  return at < 0 ? null : (keys[at + by] ?? null)
}
