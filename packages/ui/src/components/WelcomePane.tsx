import type { JSX } from 'react'
import { shortcutLabel } from '../lib/platform'
import { Button } from './Button'
import { FlotiMarkIcon, TerminalIcon } from './icons'

export interface WelcomePaneProps {
  roots: string[]
  projectCount: number
  onAddRoot: () => void
  /** Scaffold a workspace. The same action first run offers, still reachable. */
  onCreateWorkspace?: (() => void) | undefined
  /** Open the new-session launcher - what an empty workspace is usually for. */
  onNewSession?: (() => void) | undefined
}

/** Shown when no project is selected. Names the roots being scanned so an empty
 * sidebar is diagnosable without opening settings. */
export function WelcomePane({
  roots,
  projectCount,
  onAddRoot,
  onCreateWorkspace,
  onNewSession
}: WelcomePaneProps): JSX.Element {
  return (
    <div
      data-welcome-pane
      // It stands in for the pane itself when there is none, so apart from
      // what is beside it, it has a pane's edge.
      className="grid h-full place-items-center rounded-island bg-surface px-8 apart:border apart:border-border"
    >
      <div className="max-w-md text-center">
        {/* The mark at watermark scale, standing in for the wordmark that used
            to head this pane - the same argument the title bar's comment makes,
            with more force here: "Floti" set above the Floti mark says the name
            twice to someone already looking at the app.

            A faint silhouette - the solid ship at 35% of `fg-subtle`, about the
            hairline's value - because this is the empty state of the workspace
            column and the one thing on it that must read is the sentence saying
            what to do next. A watermark that wins that contest has become a
            splash screen.

            The alpha is on the **element**, not in the colour. CSS `opacity`
            composites the mark once, so it stays flat at any size whatever it
            is drawn from; a semi-transparent `currentColor` would be painted
            per shape, and a mark of overlapping shapes would darken where they
            cross. The mark is one path today, and this keeps it from mattering.

            Which leaves the colour opaque, and `fg-subtle` is the one token
            carrying the same value in both modes (#75798C, theme.css) - so a
            single opacity lands on the same composite either side: at 35%, the
            hairline the rest of the app draws its edges with.

            Vector, so at 192px it is drawn at 192px rather than resampled from
            the icon file's 256px image, which would be the softest thing on
            the pane. */}
        <FlotiMarkIcon
          width={192}
          height={192}
          role="img"
          aria-label="Floti"
          aria-hidden={false}
          className="mx-auto text-fg-subtle opacity-35"
        />
        <p className="mt-8 text-body text-fg-muted">
          {projectCount === 0
            ? 'Point Floti at a folder to get started.'
            : onNewSession
              ? 'Start a session, or pick a project on the left.'
              : 'Pick a project on the left.'}
        </p>
        {projectCount > 0 && onNewSession && (
          <Button
            kind="main"
            icon={<TerminalIcon width={16} height={16} />}
            onClick={onNewSession}
            className="mt-4"
          >
            New session
            <span className="font-mono text-[11.5px] font-normal opacity-60">{shortcutLabel('N')}</span>
          </Button>
        )}

        {roots.length > 0 && (
          <div className="mt-6 text-left">
            <p className="mb-1 text-label text-fg-subtle">
              Scanning
            </p>
            <ul>
              {roots.map((root) => (
                <li
                  key={root}
                  className="truncate py-1 font-mono text-code text-fg-muted"
                  title={root}
                >
                  {root}
                </li>
              ))}
            </ul>
          </div>
        )}

        <div className="mt-5 flex flex-wrap justify-center gap-2">
          <Button onClick={onAddRoot}>Add a folder</Button>
          {onCreateWorkspace && (
            <Button data-welcome-create-workspace onClick={onCreateWorkspace}>
              Create a workspace
            </Button>
          )}
        </div>
      </div>
    </div>
  )
}
