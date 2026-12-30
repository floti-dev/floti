import { Talking, type TalkPlace } from '@floti/core/speech'

/** A place in one of the app's windows. */
export interface WindowPlace extends TalkPlace {
  /** What the keyboard is in when the words go here. */
  element: () => HTMLElement | null
}

/** The talking of the whole app, which knows the windows its places are in. */
export class WindowTalking extends Talking<WindowPlace> {
  /** The place that has the keyboard, by the element that has it. */
  placeOf(focused: Element | null): string | null {
    if (focused === null) return null
    for (const [key, place] of this.places) if (place.element()?.contains(focused) === true) return key
    return null
  }

  /** A window shows nothing any more: what is talked into there ends, and is written down. */
  hidden(view: Window | null): void {
    if (this.into === null) return
    const element = this.into.element()
    if (element === null || element.ownerDocument.defaultView === view) this.finish()
  }
}
