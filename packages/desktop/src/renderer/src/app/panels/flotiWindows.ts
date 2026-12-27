import type { OwnWindow } from '@floti/ui'

/**
 * The windows this renderer draws: Floti's own, and one for each panel that is
 * out (`panelWindows.ts`). What listens to the keyboard, or asks which window
 * somebody is in, asks here.
 */

/** The name main knows each open panel window by (`main/panelWindows.ts`). */
const names = new Map<Window, string>()
const attached = new Set<{ attach: (view: OwnWindow) => () => void; detach: Map<Window, () => void> }>()

/** Counts a panel window in while it is open. Returns what counts it out. */
export function addPanelWindow(view: OwnWindow, name: string): () => void {
  names.set(view, name)
  for (const { attach, detach } of attached) detach.set(view, attach(view))
  return () => {
    names.delete(view)
    for (const { detach } of attached) {
      detach.get(view)?.()
      detach.delete(view)
    }
  }
}

/** The name of the panel window `view` is, or undefined for Floti's window. */
export const panelWindowName = (view: Window | null): string | undefined => (view === null ? undefined : names.get(view))

/** The window main calls `name`, Floti's own for undefined, or null once it is gone. */
export const windowNamed = (name: string | undefined): Window | null =>
  name === undefined ? window : ([...names].find(([, each]) => each === name)?.[0] ?? null)

/** Does `attach` to every window there is, and to each that opens. Returns what undoes it in them all. */
export function eachWindow(attach: (view: OwnWindow) => () => void): () => void {
  const one = { attach, detach: new Map<Window, () => void>() }
  for (const view of [window, ...names.keys()] as OwnWindow[]) one.detach.set(view, attach(view))
  attached.add(one)
  return () => {
    attached.delete(one)
    for (const detach of one.detach.values()) detach()
  }
}

/** The window somebody is in, or null while that is none of them. */
export const windowInFront = (): Window | null => [window, ...names.keys()].find((view) => view.document.hasFocus()) ?? null

/** Calls `listener` as the answer of `windowInFront` changes, or may have. */
export const onWindowInFront = (listener: () => void): (() => void) =>
  eachWindow((view) => {
    view.addEventListener('focus', listener)
    view.addEventListener('blur', listener)
    return () => {
      view.removeEventListener('focus', listener)
      view.removeEventListener('blur', listener)
    }
  })
