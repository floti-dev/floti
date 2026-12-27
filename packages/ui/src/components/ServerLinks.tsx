import { Fragment, useState, type JSX } from 'react'
import type { PublicLink, ServerShare } from '@floti/core/types'
import { buttonClass } from './Button'

export interface ServerLinksProps {
  /** The servers a session runs, those that may be shared. */
  servers: readonly ServerShare[]
  onOpen: (address: string) => void
  /** Resolves true once the address is on the clipboard. */
  onCopy: (address: string) => Promise<boolean>
  /** Shares a server, or stops: by its public link, or the one on the tailnet. */
  onShare: (server: ServerShare, share: boolean, isPublic: boolean) => void
}

const PHASE: Record<ServerShare['phase'], string> = {
  private: 'Not shared',
  stopped: 'Not shared',
  debugger: 'Not shared',
  refused: 'Its server refuses the link',
  starting: 'Sharing…',
  shared: 'Shared',
  failed: 'Could not be shared'
}

/** The public link of a server nobody has asked for one. */
const NOT_PUBLIC: PublicLink = { phase: 'private', address: null, problem: null, allowAt: null, settling: false }

const QUIET = buttonClass('quiet', 'xs')

/**
 * A row for each server: its link, to open, copy and stop, or the button that
 * shares it. Where its host makes public links, that one has a row of its own
 * under it, marked as public.
 */
export function ServerLinks({ servers, onOpen, onCopy, onShare }: ServerLinksProps): JSX.Element | null {
  const [copied, setCopied] = useState<string | null>(null)
  if (servers.length === 0) return null
  const link = (address: string): JSX.Element => (
    <button
      type="button"
      title={address}
      onClick={() => onOpen(address)}
      className="mr-auto min-w-0 truncate font-mono text-[11px] text-fg hover:underline"
    >
      {address}
    </button>
  )
  const copy = (address: string): JSX.Element => (
    <button
      type="button"
      onClick={() => void onCopy(address).then((done) => setCopied(done ? address : null))}
      className={QUIET}
    >
      {copied === address ? 'Copied' : 'Copy link'}
    </button>
  )
  const publicRow = (server: ServerShare, open: PublicLink | null): JSX.Element => {
    const { phase, address, problem, allowAt, settling } = open ?? NOT_PUBLIC
    const port = String(server.port)
    const under = address !== null || phase === 'starting'
    return (
      <li data-public-link={phase} className="flex flex-col">
        <div className="flex items-center gap-1.5">
          <span className={address === null ? 'shrink-0 text-fg-subtle' : 'shrink-0 text-warn'}>Public</span>
          {address === null ? (
            <span className="mr-auto min-w-0 text-fg-muted">{problem ?? PHASE[phase]}</span>
          ) : (
            link(address)
          )}
          {address !== null && copy(address)}
          {allowAt !== null && (
            <button type="button" onClick={() => onOpen(allowAt)} className={QUIET}>
              Allow in Tailscale
            </button>
          )}
          <button
            type="button"
            aria-label={`${under ? 'Stop sharing' : 'Share'} port ${port} publicly`}
            onClick={() => onShare(server, !under, true)}
            className={QUIET}
          >
            {under ? 'Stop sharing' : 'Share publicly'}
          </button>
        </div>
        {settling && <span className="text-fg-subtle">Can take a minute to open the first time</span>}
      </li>
    )
  }
  return (
    <ul data-server-links aria-label="Links" className="m-0 flex list-none flex-col gap-0.5 px-3.5 pb-2.5 text-meta">
      {servers.map((server) => {
        const { session, port, phase, address, public: open } = server
        return (
          <Fragment key={`${String(session)}:${String(port)}`}>
            <li data-server-link={phase} className="flex items-center gap-1.5">
              {address === null ? (
                <span className="mr-auto min-w-0 truncate text-fg-muted">
                  <span className="text-fg-subtle">Port {port}</span>{' '}
                  {open?.address != null && PHASE[phase] === PHASE.private ? 'Public only' : PHASE[phase]}
                </span>
              ) : (
                link(address)
              )}
              {address !== null && copy(address)}
              {phase !== 'starting' && phase !== 'debugger' && (
                <button
                  type="button"
                  aria-label={`${address === null ? 'Share' : 'Stop sharing'} port ${String(port)}`}
                  onClick={() => onShare(server, address === null, false)}
                  className={QUIET}
                >
                  {address === null ? 'Share' : 'Stop sharing'}
                </button>
              )}
            </li>
            {open !== undefined && phase !== 'debugger' && publicRow(server, open)}
          </Fragment>
        )
      })}
    </ul>
  )
}
