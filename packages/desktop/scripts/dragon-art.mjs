/**
 * Cuts the app icon's art out of the brand's colour mark: the ship's dragon
 * alone, white with its ember eye. Every path is the designer's, clipped at
 * the edges of the cut and recoloured; nothing is drawn here.
 *
 * `make-icon.mjs` writes what this returns to `assets/brand` and renders the
 * icons from it.
 */

/** The app's dark ground, `canvas` of the Nocturne theme. */
export const GROUND = '#12131f'
export const DRAGON = '#ffffff'
export const EYE = '#e2603a'

/** Left of this is the ship. */
const DRAGON_LEFT = 191

/** The part of the mark's artboard each icon shows, `[x, y, side]`. */
export const SQUARE_WINDOW = [177, 53, 108]
export const CIRCLE_WINDOW = [174, 50, 114]

/** How many numbers follow each command the artwork uses. */
const TAKES = { M: 2, L: 2, C: 6, Z: 0 }

/**
 * A path's closed outlines, each a list of segments: two points for a line,
 * four for a cubic. The artwork uses absolute M, L, C and Z only; anything
 * else is refused rather than misread.
 */
export function outlines(d) {
  const found = []
  let segments = []
  let start = null
  let at = null
  const close = () => {
    if (start !== null && (at[0] !== start[0] || at[1] !== start[1])) segments.push([at, start])
    if (segments.length > 0) found.push(segments)
    segments = []
  }
  for (const [, command, rest] of d.matchAll(/([A-Za-z])([^A-Za-z]*)/g)) {
    const takes = TAKES[command]
    const numbers = (rest.match(/-?\d*\.?\d+/g) ?? []).map(Number)
    if (takes === undefined || (takes === 0 ? numbers.length > 0 : numbers.length === 0 || numbers.length % takes > 0)) {
      throw new Error(`the artwork has a path command this does not read: ${command}${rest.slice(0, 40)}`)
    }
    if (command === 'Z') {
      close()
      at = start
      continue
    }
    for (let i = 0; i < numbers.length; i += takes) {
      const points = []
      for (let k = i; k < i + takes; k += 2) points.push([numbers[k], numbers[k + 1]])
      if (command === 'M' && i === 0) {
        if (segments.length > 0) close()
        start = points[0]
      } else {
        segments.push([at, ...points])
      }
      at = points[points.length - 1]
    }
  }
  if (segments.length > 0) close()
  return found
}

const mix = (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]

/** A segment cut in two at `t`, by de Casteljau's construction. */
function split(segment, t) {
  const before = [segment[0]]
  const after = [segment[segment.length - 1]]
  let points = segment
  while (points.length > 1) {
    points = points.slice(1).map((point, i) => mix(points[i], point, t))
    before.push(points[0])
    after.unshift(points[points.length - 1])
  }
  return [before, after]
}

const pointAt = (segment, t) => (t <= 0 ? segment[0] : t >= 1 ? segment[segment.length - 1] : split(segment, t)[1][0])

/** Where along a segment `side` changes sign, in order. */
function crossings(segment, side) {
  const STEPS = 64
  const found = []
  for (let i = 0; i < STEPS; i++) {
    let low = i / STEPS
    let high = (i + 1) / STEPS
    const inside = side(pointAt(segment, low)) >= 0
    if (side(pointAt(segment, high)) >= 0 === inside) continue
    for (let k = 0; k < 50; k++) {
      const middle = (low + high) / 2
      if (side(pointAt(segment, middle)) >= 0 === inside) low = middle
      else high = middle
    }
    found.push((low + high) / 2)
  }
  return found
}

/**
 * The outline's part on one side of a line across the artboard: `axis` 0 for
 * an upright line and 1 for a level one, `keep` 1 for what is past `edge` and
 * -1 for what is before it. An outline cut in several places comes back as
 * several, each closed along the line.
 */
export function clip(outline, axis, edge, keep) {
  const side = (point) => (point[axis] - edge) * keep
  const onEdge = (point) => (axis === 0 ? [edge, point[1]] : [point[0], edge])
  const pieces = outline.flatMap((segment) => {
    const cuts = crossings(segment, side)
    const parts = []
    let rest = segment
    let from = 0
    for (const cut of cuts) {
      const [before, after] = split(rest, (cut - from) / (1 - from))
      const corner = onEdge(after[0])
      before[before.length - 1] = corner
      after[0] = corner
      parts.push(before)
      rest = after
      from = cut
    }
    parts.push(rest)
    const first = side(segment[0]) >= 0
    return parts.map((part, i) => ({ part, inside: i % 2 === 0 ? first : !first }))
  })
  if (pieces.every((piece) => piece.inside)) return [outline]
  if (!pieces.some((piece) => piece.inside)) return []

  // The runs of the outline that are kept, each from the line back to it.
  const begin = pieces.findIndex((piece, i) => piece.inside && !pieces.at(i - 1).inside)
  const runs = []
  for (let i = 0; i < pieces.length; i++) {
    const at = (begin + i) % pieces.length
    if (!pieces[at].inside) continue
    if (!pieces.at(at - 1).inside) runs.push([])
    runs.at(-1).push(pieces[at].part)
  }
  // Along the line the outline's inside lies between each odd crossing and the
  // next, so a run is closed to the crossing it shares that stretch with.
  const along = 1 - axis
  const ends = runs
    .flatMap((run, i) => [
      { run: i, at: run[0][0], entry: true },
      { run: i, at: run.at(-1).at(-1), entry: false }
    ])
    .sort((a, b) => a.at[along] - b.at[along])
  const next = new Map()
  for (let i = 0; i < ends.length; i += 2) {
    const [one, other] = [ends[i], ends[i + 1]]
    if (one.entry === other.entry) throw new Error('an outline crosses itself on the edge of the cut')
    const [leaves, enters] = one.entry ? [other, one] : [one, other]
    next.set(leaves.run, enters.run)
  }
  const closed = []
  while (next.size > 0) {
    const first = next.keys().next().value
    const loop = []
    for (let run = first; next.has(run); ) {
      const to = next.get(run)
      next.delete(run)
      loop.push(...runs[run], [runs[run].at(-1).at(-1), runs[to][0][0]])
      run = to
    }
    closed.push(loop)
  }
  return closed
}

const number = (value) => String(Number(value.toFixed(3)))
const pair = (point) => `${number(point[0])} ${number(point[1])}`

function pathData(cut) {
  return cut
    .map((outline) => {
      const drawn = outline.map((segment) =>
        segment.length === 2 ? `L${pair(segment[1])}` : `C${segment.slice(1).map(pair).join(' ')}`
      )
      return `M${pair(outline[0][0])}${drawn.join('')}Z`
    })
    .join('')
}

/**
 * The dragon out of `mark` (`mark-colour.svg`'s text), cut off below at
 * `bottom`: the body's path data and the eye's.
 */
export function cutDragon(mark, bottom) {
  const cut = (className) => {
    const drawn = [...mark.matchAll(/<path d="([^"]*)" class="([^"]*)"\/>/g)].filter((path) => path[2] === className)
    if (drawn.length === 0) throw new Error(`the mark has no path of class ${className}`)
    return pathData(
      drawn
        .flatMap((path) => outlines(path[1]))
        .flatMap((outline) => clip(outline, 0, DRAGON_LEFT, 1))
        .flatMap((outline) => clip(outline, 1, bottom, -1))
    )
  }
  return { body: cut('cls-1'), eye: cut('cls-2') }
}

/** The dragon as SVG elements: in its colours, or `alone`, its eye an opening, for an icon the system tints. */
function dragon(mark, bottom, alone = false) {
  const { body, eye } = cutDragon(mark, bottom)
  return `<path fill="${DRAGON}" d="${body}"/>${alone ? '' : `\n  <path fill="${EYE}" d="${eye}"/>`}`
}

const svg = ([x, y, side], drawn) =>
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${[x, y, side, side].map(number).join(' ')}">\n  ${drawn}\n</svg>\n`

/** The icon on a square ground with no rounding. */
export function squareIcon(mark, window = SQUARE_WINDOW) {
  const [x, y, side] = window
  const ground = `<rect x="${number(x)}" y="${number(y)}" width="${number(side)}" height="${number(side)}" fill="${GROUND}"/>`
  return svg(window, `${ground}\n  ${dragon(mark, y + side)}`)
}

/** The icon on a round ground, which the neck runs off. */
export function circleIcon(mark, window = CIRCLE_WINDOW) {
  const [x, y, side] = window
  const circle = `cx="${number(x + side / 2)}" cy="${number(y + side / 2)}" r="${number(side / 2)}"`
  return svg(
    window,
    `<clipPath id="ground"><circle ${circle}/></clipPath>\n  <circle ${circle} fill="${GROUND}"/>\n  <g clip-path="url(#ground)">\n  ${dragon(mark, y + side)}\n  </g>`
  )
}

/** The dragon with no ground, its neck running to the bottom of the window. */
export function bareDragon(mark, window, alone = false) {
  return svg(window, dragon(mark, window[1] + window[2], alone))
}
