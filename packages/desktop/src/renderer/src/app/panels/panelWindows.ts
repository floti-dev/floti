import { PANES_MOVED_EVENT, type OwnWindow } from '@floti/ui'
import type { PanelWindowPlace } from '../../../../shared/panelWindows'
import { desktop } from '../bridge'
import { namePanelWindow } from './panelWindowNames'

/**
 * A window of its own for a panel, drawn from here: `about:blank`, opened by a
 * name main gives once (`main/panelWindows.ts`). It runs nothing itself, so
 * whatever is put in it goes on as it was in this window.
 */

/** The longest a window stays hidden for its styles: one that never came must not keep it so. */
const STYLES_MS = 2000

export interface PanelWindow {
  view: OwnWindow
  /** Where the panel goes in it. */
  slot: HTMLElement
  /** The panel is in it: it comes on screen. */
  show: () => void
  /** The panel is out of it: it goes. */
  close: () => void
}

const isStyle = (node: Element): boolean =>
  node instanceof HTMLStyleElement || (node instanceof HTMLLinkElement && node.rel === 'stylesheet')

/** Keeps `to` drawn with this window's styles, theme and shape. Answers once what is there now has loaded. */
function dress(view: OwnWindow): { ready: Promise<unknown>; stop: () => void } {
  const to = view.document
  const copies = new Map<Element, HTMLElement>()
  const copyStyles = (): Promise<unknown>[] => {
    const loads: Promise<unknown>[] = []
    const sources = [...document.head.children].filter(isStyle)
    for (const [source, copy] of copies) {
      if (sources.includes(source)) continue
      copy.remove()
      copies.delete(source)
    }
    // From the last, so that each is put before the one that follows it: their order decides between them.
    let next: HTMLElement | null = null
    for (const source of sources.reverse()) {
      let copy = copies.get(source)
      if (copy === undefined) {
        copy = to.importNode(source, true) as HTMLElement
        if (source instanceof HTMLLinkElement) {
          copy.setAttribute('href', source.href)
          const link = copy
          loads.push(new Promise((resolve) => ['load', 'error'].forEach((what) => link.addEventListener(what, resolve))))
        }
        copies.set(source, copy)
        to.head.insertBefore(copy, next)
      } else if (source instanceof HTMLStyleElement && copy.textContent !== source.textContent) {
        copy.textContent = source.textContent
      }
      next = copy
    }
    return loads
  }
  const from = document.documentElement
  const copyLook = (): void => {
    const root = to.documentElement
    for (const { name } of [...root.attributes]) if (!from.hasAttribute(name)) root.removeAttribute(name)
    for (const { name, value } of from.attributes) if (root.getAttribute(name) !== value) root.setAttribute(name, value)
  }

  copyLook()
  const loads = copyStyles()
  const styles = new MutationObserver(() => void copyStyles())
  styles.observe(document.head, { childList: true, subtree: true, characterData: true })
  const look = new MutationObserver(() => {
    copyLook()
    // A web page's view takes the corner its panel has now, as it does at home (`applyShape`).
    view.dispatchEvent(new view.Event(PANES_MOVED_EVENT))
  })
  look.observe(from, { attributes: true })
  return {
    ready: Promise.race([Promise.all(loads), new Promise((resolve) => setTimeout(resolve, STYLES_MS))]),
    stop: () => {
      styles.disconnect()
      look.disconnect()
    }
  }
}

/** The strip the system draws the window's buttons over, which moves it, and the panel's place under it. */
function furnish(to: Document, title: string): HTMLElement {
  to.title = title
  const strip = to.createElement('div')
  strip.style.cssText = 'position:absolute;inset:0 0 auto;height:36px;-webkit-app-region:drag'
  const slot = to.createElement('div')
  slot.className = 'card'
  slot.style.cssText = 'position:absolute;inset:36px var(--floti-gap) var(--floti-gap);overflow:clip'
  to.body.append(strip, slot)
  return slot
}

/**
 * Opens a window, hidden until `show`. `onGoing` takes the panel back out of
 * it: somebody closed it, or it is gone already. Null when main refuses.
 */
export async function openPanelWindow(title: string, place: PanelWindowPlace, onGoing: () => void): Promise<PanelWindow | null> {
  const name = await desktop.invoke('panelWindow:open', place)
  const view = name === null ? null : (window.open('about:blank', name) as OwnWindow | null)
  if (name === null || view === null) return null
  namePanelWindow(view, name)

  const { ready, stop } = dress(view)
  let isGoing = false
  const going = (): void => {
    if (isGoing) return
    isGoing = true
    stop()
    offClosing()
    offClosed()
    onGoing()
  }
  const close = (): void => {
    going()
    desktop.send('panelWindow:close', { name })
  }
  const offClosing = desktop.on('panelWindow:closing', (closing) => {
    if (closing.name === name) close()
  })
  const offClosed = desktop.on('panelWindow:closed', (closed) => {
    if (closed.name === name) going()
  })
  const slot = furnish(view.document, title)
  await ready
  // Its main window went, or it was refused after all, while its styles loaded.
  if (isGoing) return null
  return { view, slot, show: () => desktop.send('panelWindow:show', { name }), close }
}
