import { useCallback, useEffect, useLayoutEffect, useState, useSyncExternalStore } from 'react'
import { desktop } from '../bridge'
import { onWindowInFront, panelWindowName, windowInFront } from './flotiWindows'
import { createPanelBodies, type PanelBodies } from './panelBody'
import { createPanelScroll, type PanelScroll } from './panelScroll'
import { createPanelWindowKeeper, type PanelOut, type PanelWindowActs, type PanelWindowKeeper } from './panelWindowKeeper'
import type { PanelWindow } from './panelWindows'

/** Which window somebody is in: Floti's (`panel` is null), that of a panel by its `paneId`, or none of them. */
export type InFront = { panel: string | null } | null

export interface PanelWindows extends Pick<PanelWindowKeeper, 'float' | 'floatQuietly' | 'giveBack'> {
  bodies: PanelBodies
  scroll: PanelScroll
  keeper: PanelWindowKeeper
  /** The windows that are open, by their panel's `paneId`. */
  open: ReadonlyMap<string, PanelWindow>
  inFront: InFront
  /** The same, as it is this moment. */
  inFrontNow: () => InFront
  /** Brings a panel's window to the front, once what changed with it is drawn. */
  raise: (id: string) => void
  /** What was asked to come to the front last. */
  asked: { id: string } | null
}

/** Where what the panels show is drawn, and the windows of those that are out in one. */
export function usePanelWindows(): PanelWindows {
  const [{ bodies, keeper, scroll }] = useState(() => {
    const scroll = createPanelScroll()
    const bodies = createPanelBodies(scroll.follow)
    return { bodies, scroll, keeper: createPanelWindowKeeper(bodies) }
  })
  const open = useSyncExternalStore(keeper.subscribe, keeper.all)
  const [asked, setAsked] = useState<{ id: string } | null>(null)
  const inFrontNow = useCallback((): InFront => {
    const front = windowInFront()
    return front && { panel: [...keeper.all()].find(([, { view }]) => view === front)?.[0] ?? null }
  }, [keeper])
  const said = useSyncExternalStore(onWindowInFront, () => JSON.stringify(inFrontNow()))
  return {
    bodies,
    scroll,
    keeper,
    open,
    inFront: JSON.parse(said) as InFront,
    inFrontNow,
    raise: useCallback((id: string) => setAsked({ id }), []),
    asked,
    float: keeper.float,
    floatQuietly: keeper.floatQuietly,
    giveBack: keeper.giveBack
  }
}

/** Keeps the windows to the panels that are out, and the bodies to those `drawn`. */
export function useWindowsFollow({ bodies, keeper, open, asked }: PanelWindows, out: readonly PanelOut[], drawn: readonly string[], acts: PanelWindowActs): void {
  useLayoutEffect(() => keeper.actWith(acts))
  const kept = JSON.stringify(drawn)
  const wanted = JSON.stringify(out.map(({ id, title }) => [id, title]))
  // Read by what it says: a session that works draws the window several times a minute.
  // Before it is painted, so that a panel that returns is in its place as that is drawn.
  useLayoutEffect(() => {
    keeper.settle(out)
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `wanted` is what of `out` a window is opened or closed for
  }, [keeper, wanted])
  // One that just took over a window is in it before it is among the drawn.
  useLayoutEffect(() => bodies.keep([...(JSON.parse(kept) as string[]), ...keeper.all().keys()]), [bodies, keeper, kept, open])
  // After what gives the keyboard to a panel here, as this was asked for last and has to win.
  useEffect(() => {
    const name = asked === null ? undefined : panelWindowName(keeper.all().get(asked.id)?.view ?? null)
    if (name !== undefined) desktop.send('panelWindow:show', { name })
  }, [asked, keeper])
}
