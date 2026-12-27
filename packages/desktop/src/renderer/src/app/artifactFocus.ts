import { isHTMLElement, type OwnWindow } from '@floti/ui'

/**
 * A page's script may call `focus()` with nobody having touched the page, and
 * the keys somebody is typing elsewhere would go to it. So an artifact's frame
 * keeps the keyboard only when a person gave it: by a press in it, or by Tab.
 * Otherwise what had it gets it back.
 */

/** The focus moves with no event here from one frame to another, and while the window is behind, so it is also looked at this often. */
export const LOOK_EVERY_MS = 250
/** How long after a press a frame may take the focus for it. */
const PRESS_MS = 1000
/** How long Chromium holds a gesture as recent (`navigator.userActivation`). */
const GESTURE_MS = 5000

export interface FocusGuard {
  /** The window the artifact shows in. */
  view: OwnWindow
  /** Whether an element is the frame of the artifact guarded. */
  isFrame: (element: Element | null) => boolean
  /** How many ms ago somebody pressed a button in the window, its frames included; null when nobody has. */
  pressedAgo: () => Promise<number | null>
}

/** Follows the focus until the function returned is called. */
export function guardFocus({ view, isFrame, pressedAgo }: FocusGuard): () => void {
  const { document } = view
  let last: HTMLElement | null = null
  /** A person gave the frame the focus it has. */
  let given = false
  let asking = false
  let tabbed = false
  let ownPress = -Infinity
  let ownGesture = -Infinity

  /** Whether a person is at the frame: the window itself hears only of presses and keys outside it. */
  const wanted = async (): Promise<boolean> => {
    if (tabbed) return true
    const now = performance.now()
    const ago = await pressedAgo()
    if (ago !== null && ago < PRESS_MS && ago < now - ownPress) return true
    // A touch is no press to main, but a gesture that was in no part of the window's own.
    return view.navigator.userActivation?.isActive === true && now - ownGesture > GESTURE_MS && last?.localName !== 'iframe'
  }

  const look = async (): Promise<void> => {
    const at = document.activeElement
    if (!isFrame(at)) {
      last = isHTMLElement(at) && at !== document.body ? at : null
      given = false
      return
    }
    if (given || asking) return
    asking = true
    // Main not answering is no reason to take the keyboard from a page in use.
    const ok = await wanted().catch(() => true)
    asking = false
    if (document.activeElement !== at) return
    if (ok) {
      given = true
      return
    }
    ;(at as HTMLElement).blur()
    if (last?.isConnected === true) last.focus({ preventScroll: true })
  }

  const onFocus = (): void => {
    tabbed = false
    void look()
  }
  const onLook = (): void => void look()
  const onPress = (): void => {
    tabbed = false
    ownPress = ownGesture = performance.now()
  }
  // Heard on its way down: a shortcut or a terminal lets no key it took come back up.
  const onGesture = (): void => {
    tabbed = false
    ownGesture = performance.now()
  }
  const onKey = (event: KeyboardEvent): void => {
    // A terminal's Tab is its own, and prevented.
    tabbed = event.key === 'Tab' && !event.defaultPrevented
  }
  const onKeyUp = (): void => {
    tabbed = false
  }
  void look()
  document.addEventListener('focusin', onFocus)
  view.addEventListener('blur', onLook)
  view.addEventListener('pointerdown', onPress, true)
  view.addEventListener('keydown', onGesture, true)
  view.addEventListener('keydown', onKey)
  view.addEventListener('keyup', onKeyUp, true)
  const timer = setInterval(onLook, LOOK_EVERY_MS)
  return () => {
    document.removeEventListener('focusin', onFocus)
    view.removeEventListener('blur', onLook)
    view.removeEventListener('pointerdown', onPress, true)
    view.removeEventListener('keydown', onGesture, true)
    view.removeEventListener('keydown', onKey)
    view.removeEventListener('keyup', onKeyUp, true)
    clearInterval(timer)
  }
}
