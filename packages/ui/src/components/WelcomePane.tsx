import type { JSX } from 'react'
import { shortcutLabel } from '../lib/platform'
import { Button } from './Button'
import { FolderIcon, PlusIcon, TerminalIcon } from './icons'

export interface WelcomePaneProps {
  roots: string[]
  projectCount: number
  onAddRoot: () => void
  /** Scaffold a workspace. The same action first run offers, still reachable. */
  onCreateWorkspace?: (() => void) | undefined
  /** Open the new-session launcher - what an empty workspace is usually for. */
  onNewSession?: (() => void) | undefined
  /** Asks what to open, as an empty group does. */
  onAddPanel: () => void
}

/**
 * In place of the panels while nothing is open, on the canvas itself. It names
 * the folders being scanned, so that finding no projects is explained without
 * opening settings.
 */
export function WelcomePane({ roots, projectCount, onAddRoot, onCreateWorkspace, onNewSession, onAddPanel }: WelcomePaneProps): JSX.Element {
  const canStart = projectCount > 0 && onNewSession !== undefined
  return (
    <div data-welcome-pane className="flex h-full overflow-y-auto px-8 py-6">
      <div className="m-auto flex w-full max-w-[420px] flex-col items-center text-center">
        <h1 className="text-page text-fg">{projectCount === 0 ? 'No projects yet' : 'Nothing open'}</h1>
        <div className="mt-5 flex flex-wrap justify-center gap-2">
          {canStart && (
            <Button kind="main" icon={<TerminalIcon width={16} height={16} />} onClick={onNewSession}>
              New session
              <span className="font-mono text-[11.5px] font-normal opacity-60">{shortcutLabel('N')}</span>
            </Button>
          )}
          {canStart && (
            <Button kind="quiet" icon={<PlusIcon width={14} height={14} />} onClick={onAddPanel}>
              Add panel
            </Button>
          )}
          <Button kind={canStart ? 'quiet' : 'main'} onClick={onAddRoot}>
            Add a folder
          </Button>
          {onCreateWorkspace && (
            <Button kind="quiet" data-welcome-create-workspace onClick={onCreateWorkspace}>
              Create a workspace
            </Button>
          )}
          {!canStart && (
            <Button kind="quiet" icon={<PlusIcon width={14} height={14} />} onClick={onAddPanel}>
              Add panel
            </Button>
          )}
        </div>
        {roots.length > 0 && (
          <ul aria-label="Folders" className="mt-7 flex max-w-full flex-col gap-1.5">
            {roots.map((root) => (
              <li key={root} title={root} className="flex min-w-0 items-center gap-2 text-fg-subtle">
                <FolderIcon width={14} height={14} className="shrink-0" />
                <span className="truncate font-mono text-meta">{root}</span>
              </li>
            ))}
          </ul>
        )}
      </div>
    </div>
  )
}
