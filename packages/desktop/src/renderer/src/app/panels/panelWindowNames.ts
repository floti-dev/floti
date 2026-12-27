/** The name main knows each open panel window by (`main/panelWindows.ts`). */
const names = new WeakMap<object, string>()

export function namePanelWindow(view: Window, name: string): void {
  names.set(view, name)
}

/** The name of the panel window `view` is, or undefined for Floti's window. */
export function panelWindowName(view: Window | null): string | undefined {
  return view === null ? undefined : names.get(view)
}
