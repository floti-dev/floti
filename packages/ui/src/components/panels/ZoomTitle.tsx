import type { JSX } from 'react'
import type { PaneRect } from '@floti/core/types'
import { cn } from '../../lib/cn'
import { Button } from '../Button'
import { UnmaximizeIcon } from '../icons'
import { TitlePath, type TitlePathProps } from './TitlePath'

/** A panel's place in the arrangement, in shares of it. */
export interface MappedPanel {
  at: PaneRect
  /** It is the one that is zoomed. */
  zoomed: boolean
  /** It lies over the others. */
  floats: boolean
}

export interface ZoomTitleProps extends TitlePathProps {
  /** Every panel with a place, those that float last. */
  panels: readonly MappedPanel[]
  onRestore: () => void
}

/** The title bar while one panel has the room of them all: which, where the others are, and the way back to them. */
export function ZoomTitle({ parts, isGroup, panels, onRestore }: ZoomTitleProps): JSX.Element {
  const others = panels.filter(({ zoomed }) => !zoomed).length
  return (
    <>
      <TitlePath parts={parts} isGroup={isGroup} />
      <span className="shrink-0 text-secondary text-fg-muted">Zoomed</span>
      <span className="min-w-0 flex-1" />
      <PanelMap panels={panels} />
      <span className="hidden shrink-0 text-secondary text-fg-muted @[520px]/title:inline">
        {others} other {others === 1 ? 'panel' : 'panels'}
      </span>
      <Button kind="quiet" size="sm" icon={<UnmaximizeIcon width={13} height={13} />} onClick={onRestore}>
        Restore panels
      </Button>
    </>
  )
}

const MAP = { width: 27, height: 18 }

/** The arrangement in small, with the zoomed panel lit. */
function PanelMap({ panels }: Pick<ZoomTitleProps, 'panels'>): JSX.Element {
  return (
    <svg aria-hidden data-panel-map width={MAP.width} height={MAP.height} viewBox={`0 0 ${String(MAP.width)} ${String(MAP.height)}`} className="shrink-0">
      {panels.map(({ at, zoomed, floats }, index) => (
        <rect
          key={index}
          x={at.x * MAP.width + 0.5}
          y={at.y * MAP.height + 0.5}
          width={Math.max(1, at.width * MAP.width - 1)}
          height={Math.max(1, at.height * MAP.height - 1)}
          rx={1.5}
          // One that floats is parted from what it lies over.
          strokeWidth={floats ? 1 : 0}
          className={cn('stroke-canvas', zoomed ? 'fill-fg' : 'fill-fg-subtle')}
        />
      ))}
    </svg>
  )
}
