import type { WebContents } from 'electron'

const pressed = new WeakMap<object, number>()

/**
 * Keeps when a person last pressed a button in `contents`, its frames
 * included. The window hears nothing of a press in a frame, and has to tell
 * a frame somebody clicked from one that took the keyboard by itself.
 */
export function followPresses(contents: Pick<WebContents, 'on'>, now: () => number = Date.now): void {
  contents.on('before-mouse-event', (_event, mouse) => {
    if (mouse.type === 'mouseDown') pressed.set(contents, now())
  })
}

/** How many ms ago that was, or null when nobody has. */
export function pressedAgo(contents: Pick<WebContents, 'on'>, now: () => number = Date.now): number | null {
  const at = pressed.get(contents)
  return at === undefined ? null : Math.max(0, now() - at)
}
