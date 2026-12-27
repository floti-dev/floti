import type { JSX, ReactNode } from 'react'
import { cn } from '../lib/cn'
import { TitleBar } from './TitleBar'

export interface AppShellProps {
  /** What is on show, in the title bar. */
  title?: ReactNode | undefined
  /** The title bar's button for the sidebar; absent while there is none to show. */
  onToggleSidebar?: (() => void) | undefined
  /** The destinations down the left edge. */
  rail: ReactNode
  /** The sidebar, or nothing while it is hidden. */
  sidebar?: ReactNode | undefined
  children: ReactNode
  statusBar: ReactNode
  /**
   * A strip above the panes for a fact about the machine that the whole window
   * is qualified by - the CLI version guard is the only one so far. Above the
   * panes rather than over one, because a hosted TUI owns its pane and a banner
   * floating on top of it covers the composer.
   */
  banner?: ReactNode | undefined
}

/**
 * The window frame: the title strip, the rail, the sidebar, the panes, and the
 * status strip along the bottom. Nothing here knows what a pane contains.
 *
 * The rail and the bars stand on the canvas, and the sidebar and the panes are
 * cards on it (DESIGN.md 3). `gap-gutter` is the pane-gap setting: the canvas
 * round each card. At 0 the cards are flush, and one line parts them.
 *
 * `min-h-0` on the scrolling column is load-bearing: a flex child defaults to
 * `min-height: auto`, so a tall pane grows the row instead of scrolling inside
 * it, and the status bar walks off the bottom of the window.
 */
export function AppShell({ title, onToggleSidebar, rail, sidebar, children, statusBar, banner }: AppShellProps): JSX.Element {
  const hasSidebar = sidebar !== undefined && sidebar !== null
  return (
    <div className="flex h-full w-full flex-col overflow-hidden bg-canvas text-fg">
      <TitleBar sidebar={onToggleSidebar && { shown: hasSidebar, onToggle: onToggleSidebar }}>{title}</TitleBar>
      <div className="flex min-h-0 flex-1 pr-gutter">
        {rail}
        <div className="flex min-h-0 min-w-0 flex-1 gap-gutter">
          {sidebar}
          <main className={cn('flex min-h-0 min-w-0 flex-1 flex-col gap-gutter', hasSidebar && 'joined:border-l joined:border-border')}>
            {banner}
            <div className="min-h-0 flex-1">{children}</div>
          </main>
        </div>
      </div>
      {statusBar}
    </div>
  )
}
