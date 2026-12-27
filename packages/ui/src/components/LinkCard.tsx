import type { FocusEvent, JSX, PointerEvent } from 'react'
import { useCallback, useEffect, useId, useMemo, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { isElement, isNode, useOwnWindow } from '../lib/ownWindow'
import { type PopupAnchor, usePopup } from '../lib/popup'
import { CARD_STAYS_MS } from './sessionList/BesideCard'
import { TOOLTIP_DELAY_MS } from './Tooltip'

/** What a card shows of a note. */
export interface NoteStart {
  title: string
  /** As the host drew it. */
  html: string
}

/** More of a note's pieces than a card has room for. */
const PIECES = 12

interface Card {
  link: HTMLAnchorElement
  at: PopupAnchor
  path: string
  /** Null for a file that is no note, and for a note that could not be read. */
  note: NoteStart | null
}

/**
 * The card over a link to a file, once the pointer has rested on it or the
 * keyboard has been on it as long as a tooltip takes (DESIGN.md 4). A note
 * shows its title and its first lines, and any other file its path. `read` is
 * asked for a note only then. `page` is what the links stand in: a new one
 * takes the card away, as its link is gone.
 */
export function useLinkCard(
  read: ((path: string) => Promise<NoteStart | null>) | undefined,
  page: unknown
): {
  on: {
    onPointerOver?: (event: PointerEvent<HTMLElement>) => void
    onPointerOut?: (event: PointerEvent<HTMLElement>) => void
    onFocus?: (event: FocusEvent<HTMLElement>) => void
    onBlur?: () => void
  }
  card: JSX.Element | null
} {
  const [card, setCard] = useState<Card | null>(null)
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)
  /** The link that is waited on or shown. */
  const link = useRef<HTMLAnchorElement | null>(null)

  const close = useCallback(() => {
    clearTimeout(timer.current)
    link.current = null
    setCard(null)
  }, [])
  const stay = useCallback(() => clearTimeout(timer.current), [])
  const leave = useCallback(() => {
    clearTimeout(timer.current)
    timer.current = setTimeout(close, CARD_STAYS_MS)
  }, [close])
  useEffect(() => close, [close, page])

  if (read === undefined) return { on: {}, card: null }

  const rest = (target: EventTarget): void => {
    const next = linkAt(target)
    if (next === null) return
    stay()
    if (next === link.current && card !== null) return
    setCard(null)
    link.current = next
    // The card says it, and the platform's own hint would stand over it.
    next.removeAttribute('title')
    const path = next.getAttribute('data-wikilink-path') ?? ''
    const isNote = /\.(md|markdown|mdx)$/i.test(path) && !next.hasAttribute('data-wikilink-folder')
    timer.current = setTimeout(() => {
      void (isNote ? read(path).catch(() => null) : Promise.resolve(null)).then((note) => {
        if (link.current === next) setCard({ link: next, at: { below: next.getBoundingClientRect() }, path, note })
      })
    }, TOOLTIP_DELAY_MS)
  }

  return {
    on: {
      onPointerOver: (event) => rest(event.target),
      onPointerOut: (event) => {
        const from = linkAt(event.target)
        const to = event.relatedTarget
        // Between two parts of the same link is not off it.
        if (from === null || (isNode(to) && from.contains(to))) return
        if (card === null) close()
        else leave()
      },
      onFocus: (event) => {
        if (event.target.matches(':focus-visible')) rest(event.target)
      },
      onBlur: close
    },
    card: card && <LinkCard key={card.path} card={card} onEnter={stay} onLeave={leave} onDismiss={close} />
  }
}

/** The link to a file that `target` is in. */
const linkAt = (target: EventTarget): HTMLAnchorElement | null =>
  isElement(target) ? target.closest<HTMLAnchorElement>('a[data-wikilink-path]') : null

function LinkCard({
  card: { link, at, path, note },
  onEnter,
  onLeave,
  onDismiss
}: {
  card: Card
  onEnter: () => void
  onLeave: () => void
  onDismiss: () => void
}): JSX.Element {
  const view = useOwnWindow()
  const id = useId()
  const ref = useRef<HTMLDivElement>(null)
  const place = usePopup({ ref, at, onDismiss })
  const start = useMemo(() => (note === null ? null : { __html: startOf(note, view.document) }), [note, view])

  useEffect(() => {
    link.setAttribute('aria-describedby', id)
    const key = (event: KeyboardEvent): void => {
      if (event.key !== 'Escape') return
      event.preventDefault()
      event.stopPropagation()
      onDismiss()
    }
    // What it stands under has moved away.
    view.addEventListener('scroll', onDismiss, true)
    view.addEventListener('keydown', key, true)
    return () => {
      link.removeAttribute('aria-describedby')
      view.removeEventListener('scroll', onDismiss, true)
      view.removeEventListener('keydown', key, true)
    }
  }, [link, id, view, onDismiss])

  return createPortal(
    <div
      ref={ref}
      id={id}
      role="tooltip"
      data-link-card
      onPointerEnter={onEnter}
      onPointerLeave={onLeave}
      style={{ left: place?.left ?? 0, top: place?.top ?? 0, visibility: place === null ? 'hidden' : undefined }}
      className="popup fixed z-50 w-max max-w-[360px] overflow-hidden px-3.5 py-2.5 text-fg"
    >
      {note === null || start === null ? (
        <p className="break-all font-mono text-meta text-fg-muted">{path}</p>
      ) : (
        <>
          <p className="truncate text-heading">{note.title}</p>
          {start.__html !== '' && (
            // To read, not to press: its links and code are the note's own.
            <div inert className="markdown mt-1.5 max-h-44 overflow-hidden text-secondary" dangerouslySetInnerHTML={start} />
          )}
        </>
      )}
    </div>,
    view.document.body
  )
}

/** The first pieces of a note as the host drew them, without the heading that is its title. */
function startOf({ title, html }: NoteStart, document: Document): string {
  const page = document.createElement('template')
  page.innerHTML = html
  const [first] = page.content.children
  if (first?.tagName === 'H1' && first.textContent?.trim() === title) first.remove()
  while (page.content.children.length > PIECES) page.content.lastElementChild?.remove()
  return page.innerHTML.trim()
}
