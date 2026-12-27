import { useSyncExternalStore } from 'react'
import { parkFrame, placeFrame } from './frameParking'
import { PAGE_GROUND } from './pageGround'

/**
 * The frames of the artifacts open in the window, one for each (`key`), owned
 * outside React so that a page moved to another pane, or put behind another
 * panel, is not loaded again (`frameParking.ts`). A frame
 * ends when another version takes its place or when its owner says so
 * (`disposeArtifactFrames`), never because a render unmounted its slot.
 */

/** What a frame's page has done; a new object each time that changes. */
export interface ArtifactFrameState {
  url: string
  /** How often it has loaded: again when the page goes to another of its own files. */
  loads: number
  /** It tried to open an address outside, which left its frame empty, so it has none. */
  left: boolean
}

interface Kept {
  element: HTMLIFrameElement
  state: ArtifactFrameState
}

/** How soon a frame is empty after its window refused it an address. */
const LEFT_MS = 1000

const frames = new Map<string, Kept>()
const listeners = new Set<() => void>()

/**
 * An address outside, from a link or a script, is refused by the policy of the
 * window the frame is in, which leaves the frame empty. The refusal is told on
 * that window's document, and the empty frame then loads.
 */
const refusedAt = new WeakMap<Document, number>()

/** Hears of refusals in the window an artifact shows in, which can change with its panel. */
export function hearRefusals(within: Document): void {
  if (refusedAt.has(within)) return
  refusedAt.set(within, -LEFT_MS)
  within.addEventListener('securitypolicyviolation', (event) => {
    if (event.effectiveDirective === 'frame-src') refusedAt.set(within, performance.now())
  })
}

function set(kept: Kept, change: Partial<ArtifactFrameState>): void {
  kept.state = { ...kept.state, ...change }
  for (const listener of listeners) listener()
}

function make(key: string, url: string, within: Document): Kept {
  const element = within.createElement('iframe')
  // The page is an agent's work and is not trusted: scripts, on an origin of
  // its own, and nothing else.
  element.setAttribute('sandbox', 'allow-scripts')
  element.referrerPolicy = 'no-referrer'
  element.dataset['artifactFrame'] = key
  element.className = `absolute inset-0 size-full border-0 ${PAGE_GROUND}`
  element.src = url
  const kept: Kept = { element, state: { url, loads: 0, left: false } }
  element.addEventListener('load', () => {
    if (performance.now() - (refusedAt.get(element.ownerDocument) ?? -LEFT_MS) < LEFT_MS) {
      element.remove()
      set(kept, { left: true })
    } else set(kept, { loads: kept.state.loads + 1 })
  })
  return kept
}

/** Shows the page at `url` in `slot`, in the frame `key` has if that is its page. One that left has none. */
export function attachArtifactFrame(key: string, url: string, title: string, slot: HTMLElement): void {
  let kept = frames.get(key)
  if (kept === undefined || kept.state.url !== url) {
    kept?.element.remove()
    kept = make(key, url, slot.ownerDocument)
    frames.set(key, kept)
    for (const listener of listeners) listener()
  }
  kept.element.title = title
  if (!kept.state.left) placeFrame(slot, kept.element)
}

/** The slot is going away: parks the frame, unless it has already moved on to another slot. */
export function detachArtifactFrame(key: string, slot: HTMLElement): void {
  const element = frames.get(key)?.element
  if (element?.parentElement === slot) parkFrame(slot, element)
}

export function artifactFrame(key: string): HTMLIFrameElement | null {
  return frames.get(key)?.element ?? null
}

/** The address of the page `key` has, or null when it has none. */
export function artifactFrameUrl(key: string): string | null {
  return frames.get(key)?.state.url ?? null
}

/** Ends every frame whose key `gone` names. */
export function disposeArtifactFrames(gone: (key: string) => boolean): void {
  let ended = false
  for (const [key, kept] of frames) {
    if (!gone(key)) continue
    kept.element.remove()
    frames.delete(key)
    ended = true
  }
  if (ended) for (const listener of listeners) listener()
}

const subscribe = (listener: () => void): (() => void) => {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

export function useArtifactFrameState(key: string): ArtifactFrameState | null {
  return useSyncExternalStore(subscribe, () => frames.get(key)?.state ?? null)
}
