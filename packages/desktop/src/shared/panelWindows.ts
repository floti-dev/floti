/**
 * What main and the window say about a panel in a window of its own
 * (`main/panelWindows.ts`).
 */

/** On the screens, in Electron's scaled points. */
export interface WindowBounds {
  x: number
  y: number
  width: number
  height: number
}

export type PanelWindowState = 'normal' | 'maximized' | 'fullscreen'

export interface PanelWindowPlace {
  /** Where it is while it neither fills its screen nor the whole of it. Null asks for the middle of Floti's screen. */
  bounds: WindowBounds | null
  state: PanelWindowState
}

/** Where a panel window is now. */
export interface PanelWindowMoved extends PanelWindowPlace {
  name: string
  bounds: WindowBounds
}
