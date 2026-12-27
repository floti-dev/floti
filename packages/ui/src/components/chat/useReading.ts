import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type RefObject, type UIEventHandler } from 'react'
import type { ConversationView, Row } from '@floti/core/chat'
import { useOwnWindow } from '../../lib/ownWindow'
import type { ChatPlace, ReadingPlace } from './place'

/** This near the end, it follows what comes. */
const NEAR = 40
/** This far from it, there is a way back. */
const FAR = 120
/** This many screens from its start, it goes further back. */
const BACK = 1.5
/** How far past the view rows are drawn, in its heights. */
const BEYOND = '150% 0px'

interface Slot {
  readonly element: HTMLElement
  readonly show: (drawn: boolean) => void
}

export interface Reading {
  readonly scroller: RefObject<HTMLDivElement | null>
  readonly content: RefObject<HTMLDivElement | null>
  readonly onScroll: UIEventHandler
  /** A row says where it is. Answers how to stop. */
  readonly watch: (key: string, slot: Slot) => () => void
  readonly holds: (pressed: Element) => void
  /** The last row there was when the user scrolled away, or null at the end. */
  readonly leftAt: string | null
  readonly toEnd: () => void
}

interface ReadingOf extends Pick<ConversationView, 'rows' | 'earlier'> {
  place: ChatPlace
  sends: number
  onEarlier: () => void
  onLatest: () => void
}

/**
 * Keeps the reader's place in a list that grows at both ends: at its end it
 * follows what comes, and anywhere else the first row on show stays where it
 * is, whatever comes in, opens or takes another width. Only the rows near the
 * view are drawn; one that is not holds its place with the height it had.
 */
export function useReading({ rows, earlier, place, sends, onEarlier, onLatest }: ReadingOf): Reading {
  const scroller = useRef<HTMLDivElement>(null)
  const content = useRef<HTMLDivElement>(null)
  const slots = useRef(new Map<string, Slot>())
  const view = useOwnWindow()
  const near = useRef<IntersectionObserver | null>(null)
  const last = useRef(0)
  /** Something the user pressed is changing its height. */
  const pressed = useRef(false)
  const [leftAt, setLeftAt] = useState<string | null>(null)
  const now = useRef({ rows, earlier, onEarlier })
  useLayoutEffect(() => {
    now.current = { rows, earlier, onEarlier }
  })

  /** The rest is by hand, so that every move of the list is made in one place. */
  const act = useMemo(() => {
    const left = (list: HTMLElement): number => list.scrollHeight - list.clientHeight - list.scrollTop
    const topOf = (list: HTMLElement, element: Element): number => element.getBoundingClientRect().top - list.getBoundingClientRect().top
    /** The first row that shows, by halves: a long chat has thousands. */
    const firstShown = (list: HTMLElement): ReadingPlace | null => {
      const { rows } = now.current
      let [from, to] = [0, rows.length - 1]
      while (from < to) {
        const middle = (from + to) >> 1
        const slot = slots.current.get(rows[middle]?.key ?? '')
        if (slot === undefined) return null
        if (topOf(list, slot.element) + slot.element.offsetHeight > 0) to = middle
        else from = middle + 1
      }
      const key = rows[from]?.key
      const slot = key === undefined ? undefined : slots.current.get(key)
      return key === undefined || slot === undefined ? null : { key, top: topOf(list, slot.element) }
    }
    const look = (list: HTMLElement): void => {
      const far = place.at !== null && left(list) > FAR
      setLeftAt((at) => (far ? (at ?? now.current.rows.at(-1)?.key ?? '') : null))
      if (now.current.earlier === 'more' && list.scrollTop < BACK * list.clientHeight) now.current.onEarlier()
    }
    /** Puts the list where the reader is. One that is not on show has no place to keep. */
    const hold = (): void => {
      const list = scroller.current
      if (list === null || list.clientHeight === 0) return
      const slot = place.at === null ? undefined : slots.current.get(place.at.key)
      // What was read is not here any more: a new conversation, or only its end is drawn.
      if (place.at !== null && slot === undefined && now.current.rows.length > 0) place.readAt(null)
      if (place.at === null) list.scrollTop = list.scrollHeight
      else if (slot !== undefined) list.scrollTop += topOf(list, slot.element) - place.at.top
      if (pressed.current) {
        pressed.current = false
        if (left(list) < NEAR) place.readAt(null)
      }
      last.current = list.scrollTop
      look(list)
    }
    const scrolled = (): void => {
      const list = scroller.current
      if (list === null || list.clientHeight === 0) return
      const up = list.scrollTop < last.current - 0.5
      last.current = list.scrollTop
      const atEnd = left(list) < (up ? 1 : NEAR)
      place.readAt(atEnd ? null : (firstShown(list) ?? place.at))
      look(list)
    }
    const holds = (element: Element): void => {
      const list = scroller.current
      const row = element.closest<HTMLElement>('[data-row]')
      if (list === null || row === null) return
      pressed.current = true
      place.readAt({ key: row.dataset.row ?? '', top: topOf(list, row) })
    }
    return { hold, scrolled, holds }
  }, [place])

  const watch = useCallback((key: string, slot: Slot) => {
    slots.current.set(key, slot)
    near.current?.observe(slot.element)
    return () => {
      if (slots.current.get(key) === slot) slots.current.delete(key)
      near.current?.unobserve(slot.element)
    }
  }, [])

  useLayoutEffect(() => {
    const list = scroller.current
    if (list === null || typeof view.IntersectionObserver === 'undefined') return
    /** What the user is in, or has selected some of, stays drawn. */
    const isHeld = (element: Element): boolean => {
      const selection = view.document.getSelection()
      return element.contains(view.document.activeElement) || (selection !== null && !selection.isCollapsed && list.contains(selection.anchorNode))
    }
    const observer = new view.IntersectionObserver(
      (entries) => {
        for (const { target, isIntersecting, boundingClientRect } of entries) {
          const key = (target as HTMLElement).dataset.row ?? ''
          const slot = slots.current.get(key)
          if (slot?.element !== target) continue
          if (isIntersecting) slot.show(true)
          else if (boundingClientRect.height > 0 && !isHeld(target)) {
            place.setHeight(key, boundingClientRect.height)
            slot.show(false)
          }
        }
      },
      { root: list, rootMargin: BEYOND }
    )
    near.current = observer
    for (const { element } of slots.current.values()) observer.observe(element)
    return () => {
      near.current = null
      observer.disconnect()
    }
  }, [place, view])

  useLayoutEffect(() => {
    const [list, inside] = [scroller.current, content.current]
    if (list === null || inside === null || typeof view.ResizeObserver === 'undefined') return
    // It is told after the layout and before the paint, so nothing is seen to move.
    const observer = new view.ResizeObserver(act.hold)
    observer.observe(list)
    observer.observe(inside)
    return () => observer.disconnect()
  }, [act, view])

  useLayoutEffect(() => act.hold(), [act, rows, earlier])

  const toEnd = useCallback(() => {
    place.readAt(null)
    setLeftAt(null)
    onLatest()
    act.hold()
  }, [act, place, onLatest])
  const sent = useRef(sends)
  useEffect(() => {
    if (sent.current !== sends) toEnd()
    sent.current = sends
  }, [sends, toEnd])

  return { scroller, content, onScroll: act.scrolled, watch, holds: act.holds, leftAt, toEnd }
}

/** Whether a row is something the user has not seen: all but what the user said or answered. */
export function isNews(row: Row): boolean {
  return row.kind === 'text' ? row.block.kind !== 'user' : row.kind !== 'answered'
}
