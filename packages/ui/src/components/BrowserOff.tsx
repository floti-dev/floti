import { useState, type JSX } from 'react'
import { Button } from './Button'
import { EmptyState } from './EmptyState'
import { CopyIcon, GlobeIcon } from './icons'

export interface BrowserOffProps {
  /**
   * The one command that gives this desktop Chromium's sandbox, or null when
   * Floti could not write one for this computer.
   */
  command: string | null
  /** Puts the command on the clipboard; true once it is there. */
  onCopy: (command: string) => Promise<boolean>
  /** Opens the packaging notes on the sandbox in the user's own browser. */
  onReadMore: () => void
}

/**
 * What the Browser tab shows instead of a page when Floti runs without
 * Chromium's sandbox (DESIGN.md 5, "Empty states"): the pane's icon, what is
 * off, one sentence on why, and the way on - the command that turns the
 * sandbox on, in mono because it is machine text, with a button to copy it.
 */
export function BrowserOff({ command, onCopy, onReadMore }: BrowserOffProps): JSX.Element {
  const [copied, setCopied] = useState(false)
  return (
    <EmptyState
      name="browser-off"
      icon={<GlobeIcon width={18} height={18} />}
      title="The browser is off"
      actions={
        <>
          {command !== null && (
            <code className="block w-full basis-full rounded-field bg-surface-sunken px-3 py-2 text-left font-mono text-code break-all text-fg select-text">
              {command}
            </code>
          )}
          {command !== null && (
            <Button
              icon={<CopyIcon width={16} height={16} />}
              onClick={() => void onCopy(command).then(setCopied, () => setCopied(false))}
            >
              {copied ? 'Copied' : 'Copy command'}
            </Button>
          )}
          <Button kind="quiet" onClick={onReadMore}>
            How this works
          </Button>
        </>
      }
    >
      {command === null
        ? 'Chromium’s sandbox is disabled. Restart Floti with the sandbox enabled.'
        : 'Chromium’s sandbox is disabled. Run this once in a terminal, then start Floti again:'}
    </EmptyState>
  )
}
