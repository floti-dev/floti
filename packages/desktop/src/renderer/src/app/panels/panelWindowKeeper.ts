import { flushSync } from 'react-dom'
import type { FloatingWindow } from '@floti/core/types'
import type { PanelWindowPlace } from '../../../../shared/panelWindows'
import type { PanelBodies } from './panelBody'
import { keepFrameScroll } from './frameScroll'
import { keyboardInto } from './panelKeyboard'
import { openPanelWindow, type PanelWindow } from './panelWindows'

/** A panel that is out, as the arrangements have it. */
export interface PanelOut {
  id: string
  window: FloatingWindow | null
  /** What its window is called, or null while Floti cannot say yet what the panel shows. */
  title: string | null
}

/** What the arrangements do when a window says something. */
export interface PanelWindowActs {
  /** Puts a panel back in its arrangement. */
  onReturn: (id: string) => void
  /** A panel's window came to rest somewhere. */
  onMoved: (id: string, window: FloatingWindow) => void
}

export interface PanelWindowKeeper {
  /** The windows that are open, by their panel's `paneId`. */
  all: () => ReadonlyMap<string, PanelWindow>
  subscribe: (listener: () => void) => () => void
  /** Has these hear of what happens to the windows from now on. */
  actWith: (acts: PanelWindowActs) => void
  /** Moves a panel that is drawn into a window of its own. `commit` says so in its arrangement, once the panel is in it. */
  float: (id: string, place: PanelWindowPlace, commit: () => void) => Promise<void>
  /** The same for several at once, with one `commit`, and the keyboard left where it is. False, and nothing done, when a window could not be made. */
  floatQuietly: (ids: readonly string[], commit: () => void) => Promise<boolean>
  /** Opens a window for each panel that is out and has none, and closes the others. */
  settle: (out: readonly PanelOut[]) => void
  /** Gives a panel back to its arrangement, which closes its window. */
  giveBack: (id: string) => Promise<void>
}

/**
 * Keeps one window open for each panel that is out in one. Which those are is
 * the arrangements' to say (`Arrangement.floating`); this follows them.
 */
export function createPanelWindowKeeper(bodies: PanelBodies): PanelWindowKeeper {
  let acts: PanelWindowActs = { onReturn: () => undefined, onMoved: () => undefined }
  let open: ReadonlyMap<string, PanelWindow> = new Map()
  /** The panels whose windows are being made. */
  const opening = new Set<string>()
  /** Where each window is, as last said, by which one is known whose panel took another's place. */
  const places = new Map<string, FloatingWindow | null>()
  const listeners = new Set<() => void>()

  const set = (change: (next: Map<string, PanelWindow>) => void): void => {
    const next = new Map(open)
    change(next)
    open = next
    for (const listener of [...listeners]) listener()
  }
  const idOf = (made: PanelWindow): string | undefined => [...open].find(([, each]) => each === made)?.[0]

  const giveBack = async (id: string): Promise<void> => {
    await keepFrameScroll(bodies.elementOf(id))
    acts.onReturn(id)
  }

  const make = async (id: string, title: string, place: PanelWindowPlace): Promise<PanelWindow | null> => {
    opening.add(id)
    try {
      const made: PanelWindow | null = await openPanelWindow(title, place, {
        onClosing: () => {
          const now = made === null ? undefined : idOf(made)
          if (now !== undefined) void giveBack(now)
        },
        onMoved: (window) => {
          const now = made === null ? undefined : idOf(made)
          if (now === undefined) return
          places.set(now, window)
          acts.onMoved(now, window)
        }
      })
      return made
    } finally {
      opening.delete(id)
    }
  }

  /** The panels that are out, as last said: one may have gone while its window was made. */
  let wanted: ReadonlySet<string> = new Set()

  const restore = async ({ id, window }: PanelOut, title: string): Promise<void> => {
    const place: PanelWindowPlace = {
      bounds: window && { x: window.x, y: window.y, width: window.width, height: window.height },
      state: window?.state ?? 'normal'
    }
    const made = await make(id, title, place)
    if (made === null) {
      acts.onReturn(id)
      return
    }
    if (!wanted.has(id)) {
      made.close()
      return
    }
    places.set(id, window)
    bodies.sendTo(id, made.slot)
    set((next) => next.set(id, made))
    made.show(true)
  }

  const float = async (ids: readonly string[], place: PanelWindowPlace, commit: () => void, quiet: boolean): Promise<boolean> => {
    if (ids.some((id) => open.has(id) || opening.has(id))) return false
    const made = (await Promise.all(ids.map(async (id) => ({ id, own: await make(id, 'Floti', place) })))).flatMap(({ id, own }) =>
      own === null ? [] : [{ id, own }]
    )
    if (made.length < ids.length) {
      for (const { own } of made) own.close()
      return false
    }
    await Promise.all(ids.map((id) => keepFrameScroll(bodies.elementOf(id))))
    // Before its place closes up, so that what it is scrolled to and its keyboard go with it.
    for (const { id, own } of made) bodies.sendTo(id, own.slot)
    flushSync(() => {
      set((next) => made.forEach(({ id, own }) => next.set(id, own)))
      commit()
    })
    for (const { id, own } of made) {
      if (!wanted.has(id)) {
        // It closed or was replaced while its window was made.
        bodies.bringBack(id)
        own.close()
        set((next) => next.delete(id))
        continue
      }
      own.show(quiet)
      if (!quiet) keyboardInto(own.slot)
    }
    return true
  }

  return {
    all: () => open,
    subscribe(listener) {
      listeners.add(listener)
      return () => {
        listeners.delete(listener)
      }
    },

    actWith(next) {
      acts = next
    },

    async float(id, place, commit) {
      await float([id], place, commit, false)
    },
    floatQuietly: (ids, commit) => float(ids, { bounds: null, state: 'normal' }, commit, true),

    settle(out) {
      wanted = new Set(out.map(({ id }) => id))
      const fresh = out.filter(({ id }) => !open.has(id) && !opening.has(id))
      const gone = [...open.keys()].filter((id) => !wanted.has(id))
      for (const [id, made] of open) {
        if (wanted.has(id)) continue
        const at = places.get(id) ?? null
        places.delete(id)
        // Another tab in front, or a session that was resumed, in the window of the one before it.
        // One that never said where it is has no more to be known by than that it alone went and one came.
        const isOnly = gone.length === 1 && fresh.length === 1
        const heir = fresh.find((each) => each.window === at && !open.has(each.id) && (at !== null || isOnly))
        bodies.bringBack(id)
        if (heir === undefined) made.close()
        else {
          places.set(heir.id, at)
          bodies.sendTo(heir.id, made.slot)
        }
        set((next) => {
          next.delete(id)
          if (heir !== undefined) next.set(heir.id, made)
        })
      }
      for (const panel of out) {
        const { id, title } = panel
        const made = open.get(id)
        if (title === null) continue
        if (made !== undefined) made.view.document.title = title
        else if (!opening.has(id)) void restore(panel, title)
      }
    },

    giveBack
  }
}
