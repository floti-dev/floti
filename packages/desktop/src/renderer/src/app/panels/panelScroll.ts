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

/** Puts what is in `element` back where it was as it loads and grows, until it is there or somebody does something in it. */
function putBack(element: HTMLElement, parts: readonly Scrolled[]): void {
  let left = parts
  const events = ['wheel', 'pointerdown', 'keydown'] as const
  const stop = (): void => {
    observer.disconnect()
    element.removeEventListener('load', again, true)
    for (const event of events) element.removeEventListener(event, stop, true)
  }
  const again = (): void => {
    left = left.filter(({ kind, nth, top, left }) => {
      const found = alike(element, kind)[nth]
      if (found === undefined) return true
      found.scrollTop = top
      found.scrollLeft = left
      return Math.abs(found.scrollTop - top) > 1 || Math.abs(found.scrollLeft - left) > 1
    })
    if (left.length === 0) stop()
  }
  const observer = new (windowOf(element).MutationObserver)(again)
  observer.observe(element, { childList: true, subtree: true, characterData: true })
  element.addEventListener('load', again, true)
  for (const event of events) element.addEventListener(event, stop, true)
}

export function createPanelScroll(): PanelScroll {
  const drawn = new Map<string, readonly Scrolled[]>()
  const inFrames = new Map<string, readonly ScrolledPart[]>()
  const frames = new Set<HTMLIFrameElement>()
  let awaited = new Set<string>()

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
          if (!isElement(target)) return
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
      if (awaited.delete(id) && parts !== undefined) putBack(element, parts)
      else drawn.delete(id)
    },
    await(keys) {
      awaited = new Set(keys)
    }
  }
}
