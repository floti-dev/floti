import type { JSX } from 'react'
import type { PaneRect } from '@floti/core/types'

export interface GroupIconProps {
  /** Where each of its panels stands, as fractions of the whole. */
  layout: readonly PaneRect[]
  size?: number | undefined
}

/** The frame the panels are drawn in, in the icon's own units. */
const FRAME = { x: 2, y: 2.5, width: 12, height: 11 }
/** A line closer than this to the frame would close up with it. */
const LEAST = 2.5

const near = (at: number, from: number, length: number): boolean => at - from < LEAST || from + length - at < LEAST

/** A group's icon: its panels as they stand, a line between each two. */
export function GroupIcon({ layout, size = 14 }: GroupIconProps): JSX.Element {
  const lines = layout.flatMap(({ x, y, width, height }) => {
    const [left, top] = [FRAME.x + x * FRAME.width, FRAME.y + y * FRAME.height]
    return [
      ...(near(left, FRAME.x, FRAME.width) ? [] : [`M${left.toFixed(2)} ${top.toFixed(2)}v${(height * FRAME.height).toFixed(2)}`]),
      ...(near(top, FRAME.y, FRAME.height) ? [] : [`M${left.toFixed(2)} ${top.toFixed(2)}h${(width * FRAME.width).toFixed(2)}`])
    ]
  })
  return (
    <svg viewBox="0 0 16 16" width={size} height={size} fill="none" stroke="currentColor" strokeWidth={1.5} aria-hidden data-group-icon={layout.length} className="shrink-0">
      <rect {...FRAME} rx="1.5" />
      {lines.length > 0 && <path d={lines.join('')} />}
    </svg>
  )
}
