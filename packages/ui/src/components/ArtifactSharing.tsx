import type { JSX, RefObject } from 'react'
import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import type { ArtifactLink, ArtifactShare } from '@floti/core/types'
import { cn } from '../lib/cn'
import { COPY_REFUSED } from '../lib/copyFeedback'
import { usePopup } from '../lib/popup'
import { Button } from './Button'
import { IconButton } from './IconButton'
import { CloseIcon, CopyIcon, ExternalIcon, ShareIcon } from './icons'

export interface ArtifactSharingProps {
  title: string
  /** Whether its host shares anything: the host's Share web pages. */
  on: boolean
  /** Why its host can share nothing now, or null. */
  problem: string | null
  /** Its links, or undefined while it has none. */
  share: ArtifactShare | undefined
  /** Shares it for its audience, or stops; resolves to why that was refused, or null. */
  onShare: (share: boolean, isPublic: boolean) => Promise<string | null>
  onOpen: (address: string) => void
  /** Resolves true once the address is on the clipboard. */
  onCopy: (address: string) => Promise<boolean>
  /** Opens where sharing is turned on. */
  onSettings: () => void
}

/** Shares an artifact by a link on the user's tailnet, a public one or both (DESIGN.md 5, "Artifacts"). */
export function ArtifactSharing(props: ArtifactSharingProps): JSX.Element {
  const [at, setAt] = useState<DOMRect | null>(null)
  const anchorRef = useRef<HTMLButtonElement>(null)
  return (
    <>
      <Button
        ref={anchorRef}
        kind="quiet"
        size="sm"
        icon={<ShareIcon width={14} height={14} />}
        aria-label="Share"
        aria-haspopup="dialog"
        aria-expanded={at !== null}
        className={cn('font-medium', at !== null && 'bg-chosen text-fg hover:bg-chosen-hover')}
        onClick={(event) => {
          const below = event.currentTarget.getBoundingClientRect()
          setAt((open) => (open === null ? below : null))
        }}
      >
        {/* Its icon alone in a narrow header, as every action of a panel. */}
        <span className="hidden @[480px]:inline">Share</span>
      </Button>
      {at !== null && <Links {...props} at={at} anchorRef={anchorRef} onDismiss={() => setAt(null)} />}
    </>
  )
}

interface LinksProps extends ArtifactSharingProps {
  at: DOMRect
  anchorRef: RefObject<HTMLButtonElement | null>
  onDismiss: () => void
}

function Links({ title, on, problem, share, onShare, onOpen, onCopy, onSettings, at, anchorRef, onDismiss }: LinksProps): JSX.Element {
  const ref = useRef<HTMLDivElement>(null)
  const [below] = useState({ below: at })
  const place = usePopup({ ref, at: below, anchorRef, onDismiss })
  const isPlaced = place !== null
  const leave = (): void => {
    onDismiss()
    anchorRef.current?.focus()
  }
  const [asking, setAsking] = useState<'tailnet' | 'public' | null>(null)
  const isAsking = asking !== null
  // The keyboard comes with it, once it can be seen, and goes back to Share.
  useEffect(() => {
    if (isPlaced) ref.current?.focus({ preventScroll: true })
  }, [isPlaced])
  // The button pressed is off until the answer, and would leave the keyboard nowhere.
  useEffect(() => {
    if (isAsking) ref.current?.focus({ preventScroll: true })
  }, [isAsking])
  const [refused, setRefused] = useState<string | null>(null)
  const [copied, setCopied] = useState<string | null>(null)

  const section = (reach: 'tailnet' | 'public'): JSX.Element => {
    const isPublic = reach === 'public'
    const link = share?.[reach] ?? null
    return (
      <LinkSection
        isPublic={isPublic}
        link={link}
        on={on}
        busy={asking === reach}
        off={asking !== null || (problem !== null && (link === null || link.phase === 'private'))}
        copied={link !== null && link.address !== null && copied === link.address}
        onShare={(wanted) => {
          setAsking(reach)
          setRefused(null)
          void onShare(wanted, isPublic).then((why) => {
            setAsking(null)
            setRefused(why)
          })
        }}
        onOpen={onOpen}
        onCopy={(address) =>
          void onCopy(address).then((done) => {
            setCopied(done ? address : null)
            setRefused(done ? null : COPY_REFUSED)
          })
        }
      />
    )
  }

  return createPortal(
    <div
      ref={ref}
      role="dialog"
      tabIndex={-1}
      aria-label={`Share ${title}`}
      data-artifact-sharing
      style={place ?? { left: 0, top: 0 }}
      className={cn('popup fixed z-50 flex w-[424px] outline-none max-w-[calc(100vw-16px)] flex-col gap-3 p-4', place === null && 'invisible')}
      onKeyDown={(event) => {
        if (event.key !== 'Escape') return
        event.stopPropagation()
        leave()
      }}
    >
      <header className="flex items-center gap-2">
        <h2 title={title} className="min-w-0 truncate text-heading text-fg">
          Share {title}
        </h2>
        <span className="shrink-0 text-secondary text-fg-muted">Latest version</span>
        <IconButton label="Close" size="row" className="ml-auto" onClick={leave}>
          <CloseIcon width={14} height={14} />
        </IconButton>
      </header>
      {on ? (
        <>
          {problem !== null && <p className="text-secondary text-warn">{problem}</p>}
          {section('tailnet')}
          <hr className="m-0 border-0 border-t border-border" />
          {section('public')}
        </>
      ) : (
        <div className="flex items-center gap-2 text-secondary text-fg-muted">
          <span className="mr-auto">Share web pages is off.</span>
          <Button
            kind="quiet"
            size="sm"
            className="-mr-2"
            onClick={() => {
              onDismiss()
              onSettings()
            }}
          >
            Open Settings
          </Button>
        </div>
      )}
      {!on && isLink(share?.tailnet) && section('tailnet')}
      {!on && isLink(share?.public) && section('public')}
      {refused !== null && (
        <p role="alert" className="text-secondary break-words text-danger">
          {refused}
        </p>
      )}
    </div>,
    document.body
  )
}

interface LinkSectionProps {
  isPublic: boolean
  link: ArtifactLink | null
  on: boolean
  /** What was asked of it is on its way. */
  busy: boolean
  off: boolean
  copied: boolean
  onShare: (share: boolean) => void
  onOpen: (address: string) => void
  onCopy: (address: string) => void
}

function LinkSection({ isPublic, link, on, busy, off, copied, onShare, onOpen, onCopy }: LinkSectionProps): JSX.Element {
  const name = isPublic ? 'Public' : 'Tailnet'
  const is = isLink(link)
  const address = link?.address ?? null
  const allowAt = link?.allowAt ?? null
  return (
    <section aria-label={name} data-artifact-link={link?.phase ?? 'private'} className="flex flex-col gap-1.5">
      <h3 className="flex items-baseline gap-2 text-strong text-fg">
        <span className={cn(isPublic && 'text-warn')}>{name}</span>
        {isPublic && <span className="text-secondary font-normal text-fg-muted">Anyone with the link</span>}
      </h3>
      {address === null ? (
        <p className="text-secondary text-fg-muted">{on ? saysOf(link, busy) : 'Opens again once it is on'}</p>
      ) : (
        <p className="font-mono text-[12px] break-all text-fg select-text">{address}</p>
      )}
      {link?.settling === true && isPublic && <p className="text-secondary text-fg-muted">Can take a minute to open the first time</p>}
      <div className="-mx-2 flex items-center gap-1">
        {address !== null && (
          <>
            <Button kind="quiet" size="sm" icon={<ExternalIcon width={14} height={14} />} onClick={() => onOpen(address)}>
              Open link
            </Button>
            <Button kind="quiet" size="sm" icon={<CopyIcon width={14} height={14} />} onClick={() => onCopy(address)}>
              {copied ? 'Copied' : 'Copy link'}
            </Button>
          </>
        )}
        {allowAt !== null && (
          <Button kind="quiet" size="sm" onClick={() => onOpen(allowAt)}>
            Allow in Tailscale
          </Button>
        )}
        <Button
          kind="quiet"
          size="sm"
          className={cn((is || allowAt !== null) && 'ml-auto')}
          disabled={off}
          aria-label={is ? `Stop sharing, ${name}` : isPublic ? 'Share publicly' : 'Share on tailnet'}
          onClick={() => onShare(!is)}
        >
          {is ? 'Stop sharing' : 'Share'}
        </Button>
      </div>
    </section>
  )
}

/** Whether there is a link, also while it is not up: its host makes it again. One that could not be made is none. */
const isLink = (link: ArtifactLink | null | undefined): boolean => link != null && link.phase !== 'private'

/** What a link that opens nothing says. */
function saysOf(link: ArtifactLink | null, busy: boolean): string {
  if (link === null || link.phase === 'private') return busy ? 'Sharing…' : (link?.problem ?? 'Not shared')
  if (link.phase === 'starting') return 'Sharing…'
  return link.problem ?? 'Not available now. Trying again.'
}
