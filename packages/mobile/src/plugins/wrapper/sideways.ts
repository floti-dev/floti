/**
 * What says which ways a finger on a web page can still move something in it
 * sideways, for the page view to keep a drag that way and give any other to the
 * pages beside it. It runs in every frame, before what the page runs (`build.mjs`).
 */

/** What scrolls no further than this, in CSS px, hides nothing worth a drag: such a page only came out a little too wide. */
const SLIGHT = 16

/** What the page view is told: `<`, `>`, both, or neither. */
export type Ways = '' | '<' | '>' | '<>'

export function installSideways(win: Window & typeof globalThis, say: (ways: Ways) => void): void {
  const takers = takersIn(win)
  let said: Ways = ''
  const tell = (ways: Ways) => {
    said = ways
    say(ways)
  }
  win.addEventListener('touchstart', (event) => tell(waysOf(win, takers, event.composedPath())), { capture: true, passive: true })
  // A page that moves something itself, as a chart, keeps the browser from scrolling. Of a quick drag this comes too late.
  const taken = (event: Event) => {
    if (event.defaultPrevented && said !== '<>') tell('<>')
  }
  win.addEventListener('touchstart', taken, { passive: true })
  win.addEventListener('touchmove', taken, { passive: true })
}

/**
 * What the page has said it may keep the browser from scrolling on, as a chart
 * it moves itself: whoever means to has to listen with `passive: false`.
 */
function takersIn({ EventTarget: { prototype } }: Window & typeof globalThis): WeakSet<EventTarget> {
  const takers = new WeakSet<EventTarget>()
  const listen = prototype.addEventListener
  prototype.addEventListener = function (this: EventTarget | undefined, ...given: Parameters<typeof listen>) {
    const [type, , options] = given
    if (this && type === 'touchmove' && typeof options === 'object' && options?.passive === false) takers.add(this)
    return Reflect.apply(listen, this, given)
  }
  return takers
}

function waysOf(win: Window, takers: WeakSet<EventTarget>, path: readonly EventTarget[]): Ways {
  const { documentElement: root, body, scrollingElement } = win.document
  let [back, on] = [false, false]
  const add = (box: Element, { direction }: CSSStyleDeclaration) => {
    const most = box.scrollWidth - box.clientWidth
    if (most <= SLIGHT) return
    // From right to left it counts down from 0.
    const at = direction === 'rtl' ? most + box.scrollLeft : box.scrollLeft
    back ||= at > 1
    on ||= at < most - 1
  }
  for (const target of path) {
    // The two are the whole page's, below.
    if (!('nodeType' in target) || target.nodeType !== 1 || target === root || target === body) continue
    const element = target as Element
    const style = win.getComputedStyle(element)
    if (takers.has(element) || element.matches('input[type=range]') || !scrollsAcross(style.touchAction)) return '<>'
    if (/auto|scroll/.test(style.overflowX) || element.matches('input')) add(element, style)
  }
  if (root && scrollingElement) {
    const style = win.getComputedStyle(root)
    // The body's is the page's where the root says nothing.
    const { overflowX } = style.overflowX === 'visible' && body ? win.getComputedStyle(body) : style
    if (!/hidden|clip/.test(overflowX)) add(scrollingElement, style)
  }
  return `${back ? '<' : ''}${on ? '>' : ''}`
}

/** Whether the browser scrolls sideways there. Where it may not, the page has its own use for the drag. */
const scrollsAcross = (touchAction: string | undefined) => !touchAction || /auto|manipulation|pan-(x|left|right)/.test(touchAction)
