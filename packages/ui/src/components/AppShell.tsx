import type { JSX, ReactNode } from 'react'
import { cn } from '../lib/cn'
import { TitleBar } from './TitleBar'

export interface AppShellProps {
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
 * One plane (DESIGN.md 3): the sidebar and the panes stand on it, each parted
 * from the next by its own line. `gap-gutter` is the pane-gap setting, 0 unless
 * the user asks for canvas between them; the sidebar and the panes then draw
 * themselves apart (`apart:`), and this component owns only the space.
 *
 * `min-h-0` on the scrolling column is load-bearing: a flex child defaults to
 * `min-height: auto`, so a tall pane grows the row instead of scrolling inside
 * it, and the status bar walks off the bottom of the window.
 */
export function AppShell({ rail, sidebar, children, statusBar, banner }: AppShellProps): JSX.Element {
  return (
    <div className="flex h-full w-full flex-col overflow-hidden bg-bg text-fg">
      <TitleBar />
      <div className="flex min-h-0 flex-1 pr-gutter">
        {rail}
        <div className="flex min-h-0 min-w-0 flex-1 gap-gutter apart:pl-0.5">
          {sidebar}
          <main className={cn('flex min-h-0 min-w-0 flex-1 flex-col gap-gutter', sidebar !== undefined && sidebar !== null && 'joined:border-l joined:border-border')}>
            {banner}
            <div className="min-h-0 flex-1">{children}</div>
          </main>
        </div>
      </div>
      {statusBar}
    </div>
  )
}
