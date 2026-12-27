import { isElement, windowOf } from '@floti/ui'
import { artifactOriginOf } from '../../../../shared/artifacts/origin'
import type { ScrolledPart } from '../../../../shared/ipc'
import { SCROLL_TO, SCROLLED } from '../../../../shared/frameScroll'
import { parsePluginOrigin } from '../../../../shared/plugins/origin'
import { desktop } from '../bridge'
import { eachWindow } from './flotiWindows'

/**
 * Where what a panel shows was scrolled to, for when Back or Forward brings it
 * back. It is in this window's memory alone, and nothing that is opened any
 * other way is scrolled by it.
 *
 * What React draws is heard here. The page of a plugin or an artifact is on an
 * origin of its own: main has it say so itself (`main/artifacts/scroll.ts`).
 */
export interface PanelScroll {
  /** Hears what scrolls in a panel's element, which is new, and puts it back where it was if that is awaited. */
  follow: (id: string, element: HTMLElement) => void
  /** These come back next, by their panel's `paneId` or their frame's key. */
  await: (keys: readonly string[]) => void
}

/** An element that is scrolled, known by what it is and which of those it is: what is round it may differ while it loads. */
interface Scrolled {
  kind: string
  nth: number
  top: number
  left: number
}

/** How many frames it is looked after once nothing in it changes any more. */
const LOOKS_MAX = 5

/** How many things' places are remembered: those scrolled last. */
const REMEMBERED = 200

const kindOf = (element: Element): string => `${element.tagName} ${element.getAttribute('class') ?? ''}`
const alike = (within: Element, kind: string): Element[] =>
  [...within.getElementsByTagName(kind.slice(0, kind.indexOf(' ')))].filter((each) => kindOf(each) === kind)

/** The latest under `key`, with the one longest unused let go past the limit. */
function remember<T>(memory: Map<string, T>, key: string, value: T): void {
  memory.delete(key)
  memory.set(key, value)
  if (memory.size > REMEMBERED) memory.delete(memory.keys().next().value!)
}

const frameKey = ({ dataset }: HTMLIFrameElement): string | undefined => dataset['pluginFrame'] ?? dataset['artifactFrame']

/**
 * Puts what is in `element` back where it was as it loads and grows, until it is there or somebody does something in it.
 * What is drawn may go to its own top as it comes, so it is looked after for some frames more.
 */
function putBack(element: HTMLElement, parts: readonly Scrolled[], done: () => void): void {
  const view = windowOf(element)
  const events = ['wheel', 'pointerdown', 'keydown'] as const
  let looks = LOOKS_MAX
  let isAsked = false
  let isOver = false
  const stop = (): void => {
    if (isOver) return
    isOver = true
    observer.disconnect()
    element.removeEventListener('load', again, true)
    for (const event of events) element.removeEventListener(event, stop, true)
    done()
  }
  /** Whether each was there already, and puts there what was not. */
  const isThere = (): boolean =>
    parts
      .map(({ kind, nth, top, left }) => {
        const found = alike(element, kind)[nth]
        if (found === undefined) return false
        const isAt = (): boolean => Math.abs(found.scrollTop - top) <= 1 && Math.abs(found.scrollLeft - left) <= 1
        if (isAt()) return true
        found.scrollTop = top
        found.scrollLeft = left
        return false
      })
      .every(Boolean)
  const look = (): void => {
    isAsked = false
    if (isOver) return
    looks -= 1
    const isDone = isThere()
    if (looks > 0) again()
    else if (isDone) stop()
  }
  function again(): void {
    isThere()
    if (isAsked) return
    isAsked = true
    view.requestAnimationFrame(look)
  }
  const observer = new view.MutationObserver(() => {
    looks = LOOKS_MAX
    again()
  })
  observer.observe(element, { childList: true, subtree: true, characterData: true })
  element.addEventListener('load', again, true)
  for (const event of events) element.addEventListener(event, stop, true)
}

export function createPanelScroll(): PanelScroll {
  const drawn = new Map<string, readonly Scrolled[]>()
  const inFrames = new Map<string, readonly ScrolledPart[]>()
  const frames = new Set<HTMLIFrameElement>()
  let awaited = new Set<string>()
  /** The elements being put back: where they pass meanwhile is not where somebody left them. */
  const returning = new WeakSet<HTMLElement>()

  eachWindow((view) => {
    const hear = ({ source, data }: MessageEvent): void => {
      const said = data as { type?: unknown; parts?: unknown } | null
      if (said === null || typeof said !== 'object' || said.type !== SCROLLED || !Array.isArray(said.parts)) return
      for (const frame of frames) if (!frame.isConnected) frames.delete(frame)
      const key = [...frames].flatMap((frame) => (frame.contentWindow === source ? [frameKey(frame)] : []))[0]
      if (key !== undefined) remember(inFrames, key, said.parts as ScrolledPart[])
    }
    view.addEventListener('message', hear)
    return () => view.removeEventListener('message', hear)
  })

  const loaded = (frame: HTMLIFrameElement): void => {
    const key = frameKey(frame)
    if (key === undefined || (artifactOriginOf(frame.src) ?? parsePluginOrigin(frame.src)) === null) return
    frames.add(frame)
    const parts = awaited.delete(key) ? inFrames.get(key) : undefined
    void desktop
      .invoke('artifactView:scroll', { url: frame.src, follow: true })
      .then(() => {
        if (parts !== undefined) frame.contentWindow?.postMessage({ type: SCROLL_TO, parts }, '*')
      })
      .catch(() => undefined)
  }

  return {
    follow(id, element) {
      element.addEventListener(
        'scroll',
        ({ target }) => {
          if (!isElement(target) || returning.has(element)) return
          const kind = kindOf(target)
          const nth = alike(element, kind).indexOf(target)
          const others = (drawn.get(id) ?? []).filter((each) => each.kind !== kind || each.nth !== nth)
          remember(drawn, id, [...others, { kind, nth, top: target.scrollTop, left: target.scrollLeft }])
        },
        { capture: true, passive: true }
      )
      element.addEventListener(
        'load',
        ({ target }) => {
          if ((target as Element).tagName === 'IFRAME') loaded(target as HTMLIFrameElement)
        },
        true
      )
      const parts = drawn.get(id)
      if (awaited.delete(id) && parts !== undefined) {
        returning.add(element)
        putBack(element, parts, () => returning.delete(element))
      } else drawn.delete(id)
    },
    await(keys) {
      awaited = new Set(keys)
    }
  }
}
