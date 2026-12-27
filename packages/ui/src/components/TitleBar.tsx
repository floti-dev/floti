import type { JSX, ReactNode } from 'react'
import { cn } from '../lib/cn'
import { isMac } from '../lib/platform'
import { IconButton } from './IconButton'
import { FlotiMarkIcon, SidebarIcon } from './icons'

/**
 * The mark's size in the strip. Larger than the rail's 20px icons: at 20 the
 * longship's sail, dragon and waves crowd into each other. 24 leaves 6px of
 * the 36px strip above and below, and keeps the mark's ink under what a
 * checked checkbox fills (DESIGN.md, the mark).
 */
export const TITLE_MARK_SIZE = 24

export interface TitleBarProps {
  /** The sidebar's button; absent, there is none to press. */
  sidebar?: { shown: boolean; onToggle: () => void } | undefined
  /** What is on show, and what is done with it as a whole. */
  children?: ReactNode | undefined
}

/**
 * The strip that replaces the native title bar, and the window's drag region.
 *
 * Each OS draws its window controls into it (main/chrome.ts, DESIGN.md 5b).
 * On Windows the Window Controls Overlay draws min/max/close at the right,
 * which `pr-36` keeps clear, and the mark sits centred over the rail below it,
 * so the two read as one column down the window's left edge. On macOS the traffic lights sit at the left instead: the first
 * 80px are left to them - nothing interactive under them, the mark included -
 * the mark moves right of them, and there is nothing at the right to keep
 * clear.
 *
 * The window is dragged by it wherever there is no control. A button and a
 * field are no part of the drag region by themselves (`theme.css`); anything
 * else that is pressed takes `app-no-drag`.
 */
export function TitleBar({ sidebar, children }: TitleBarProps): JSX.Element {
  const mac = isMac()
  return (
    <div className={cn('app-drag flex h-9 shrink-0 items-center', mac ? 'pr-2' : 'pr-36')}>
      {mac && <span data-traffic-lights aria-hidden className="w-20 shrink-0 self-stretch" />}
      <span className="grid w-12 shrink-0 place-items-center">
        {/* The mark alone - a wordmark beside it would say "Floti" to someone
            already looking at Floti. The accessible name stays, because the
            mark is the only thing identifying the window. */}
        <FlotiMarkIcon
          width={TITLE_MARK_SIZE}
          height={TITLE_MARK_SIZE}
          role="img"
          aria-label="Floti"
          // The icons default to `aria-hidden`, which is right when a label sits
          // beside them. Nothing does here, so this one has to be announced.
          aria-hidden={false}
          className="text-accent"
        />
      </span>
      {sidebar !== undefined && (
        <IconButton label={sidebar.shown ? 'Hide sidebar' : 'Show sidebar'} size="sm" className="mr-1" onClick={sidebar.onToggle}>
          <SidebarIcon width={16} height={16} />
        </IconButton>
      )}
      <div className="@container/title flex min-w-0 flex-1 items-center gap-2 self-stretch pl-1.5">{children}</div>
    </div>
  )
}
