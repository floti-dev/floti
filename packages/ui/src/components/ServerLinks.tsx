import { useState, type JSX } from 'react'
import type { ServerShare } from '@floti/core/types'
import { buttonClass } from './Button'

export interface ServerLinksProps {
  /** The servers a session runs, those that may be shared. */
  servers: readonly ServerShare[]
  onOpen: (address: string) => void
  /** Resolves true once the address is on the clipboard. */
  onCopy: (address: string) => Promise<boolean>
  onShare: (server: ServerShare, share: boolean) => void
}

const PHASE: Record<ServerShare['phase'], string> = {
  private: 'Not shared',
  stopped: 'Not shared',
  debugger: 'Not shared',
  refused: 'Its server refuses the link',
  starting: 'Sharingâ€¦',
  shared: 'Shared',
  failed: 'Could not be shared'
}

/** A row for each server: its link, to open, copy and stop, or the button that shares it. */
export function ServerLinks({ servers, onOpen, onCopy, onShare }: ServerLinksProps): JSX.Element | null {
  const [copied, setCopied] = useState<string | null>(null)
  if (servers.length === 0) return null
  return (
    <ul data-server-links aria-label="Links" className="m-0 flex list-none flex-col gap-0.5 px-3.5 pb-2.5 text-meta">
      {servers.map((server) => {
        const { session, port, phase, address } = server
        return (
          <li key={`${String(session)}:${String(port)}`} data-server-link={phase} className="flex items-center gap-1.5">
            {address === null ? (
              <span className="mr-auto min-w-0 truncate text-fg-muted">
                <span className="text-fg-subtle">Port {port}</span> {PHASE[phase]}
              </span>
            ) : (
              <button
                type="button"
                title={address}
                onClick={() => onOpen(address)}
                className="mr-auto min-w-0 truncate font-mono text-[11px] text-fg hover:underline"
              >
                {address}
              </button>
            )}
            {address !== null && (
              <button
                type="button"
                onClick={() => void onCopy(address).then((done) => setCopied(done ? address : null))}
                className={buttonClass('quiet', 'xs')}
              >
                {copied === address ? 'Copied' : 'Copy link'}
              </button>
            )}
            {phase !== 'starting' && phase !== 'debugger' && (
              <button
                type="button"
                aria-label={`${address === null ? 'Share' : 'Stop sharing'} port ${String(port)}`}
                onClick={() => onShare(server, address === null)}
                className={buttonClass('quiet', 'xs')}
              >
                {address === null ? 'Share' : 'Stop sharing'}
              </button>
            )}
          </li>
        )
      })}
    </ul>
  )
}
