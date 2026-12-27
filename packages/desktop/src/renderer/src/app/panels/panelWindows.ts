import type { FloatingWindow } from '@floti/core/types'
import { PANES_MOVED_EVENT, type OwnWindow } from '@floti/ui'
import type { PanelWindowPlace } from '../../../../shared/panelWindows'
import { desktop } from '../bridge'
import { addPanelWindow } from './flotiWindows'

/**
 * A window of its own for a panel, drawn from here: `about:blank`, opened by a
 * name main gives once (`main/panelWindows.ts`). It runs nothing itself, so
 * whatever is put in it goes on as it was in this window.
 */

/** The longest a window stays hidden for its styles: one that never came must not keep it so. */
const STYLES_MS = 2000

export interface PanelWindow {
  view: OwnWindow
  /** Where the panel's header goes, which is the window's title bar. */
  header: HTMLElement
  /** Where what it shows goes. */
  slot: HTMLElement
  /** The panel is in it: it comes on screen. A `quiet` one takes no keyboard. */
  show: (quiet?: boolean) => void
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

/** The title bar, and the card under it on the window's ground. */
function furnish(to: Document, title: string): Pick<PanelWindow, 'header' | 'slot'> {
  to.title = title
  to.body.className = 'bg-canvas text-fg'
  to.body.style.cssText = 'display:flex;flex-direction:column;height:100vh'
  const header = to.createElement('div')
  header.style.flexShrink = '0'
  const slot = to.createElement('div')
  slot.className = 'card pane-body'
  slot.style.cssText = 'position:relative;flex:1;min-height:0;margin:0 var(--floti-gap) var(--floti-gap);overflow:clip'
  to.body.append(header, slot)
  return { header, slot }
}

export interface PanelWindowEvents {
  /** Somebody closes it, or it is gone: the panel has to come out, and then the window is closed. */
  onClosing: () => void
  /** It came to rest somewhere. */
  onMoved: (window: FloatingWindow) => void
}

/** Opens a window, hidden until `show`. Null when main refuses. */
export async function openPanelWindow(title: string, place: PanelWindowPlace, { onClosing, onMoved }: PanelWindowEvents): Promise<PanelWindow | null> {
  const name = await desktop.invoke('panelWindow:open', place)
  const view = name === null ? null : (window.open('about:blank', name) as OwnWindow | null)
  if (name === null || view === null) return null

  const { ready, stop } = dress(view)
  let isGone = false
  const ends = [
    stop,
    addPanelWindow(view, name),
    desktop.on('panelWindow:closing', (closing) => {
      if (closing.name === name) onClosing()
    }),
    desktop.on('panelWindow:closed', (closed) => {
      if (closed.name !== name || isGone) return
      end()
      onClosing()
    }),
    desktop.on('panelWindow:moved', (moved) => {
      if (moved.name === name) onMoved({ ...moved.bounds, state: moved.state })
    })
  ]
  const end = (): void => {
    if (isGone) return
    isGone = true
    for (const each of ends) each()
  }
  const places = furnish(view.document, title)
  await ready
  // Floti's window went, or it was refused after all, while its styles loaded.
  if (isGone) return null
  return {
    view,
    ...places,
    show: (quiet = false) => desktop.send('panelWindow:show', { name, quiet }),
    close: () => {
      end()
      desktop.send('panelWindow:close', { name })
    }
  }
}
