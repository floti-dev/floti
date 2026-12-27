import { useEffect, useLayoutEffect, useRef } from 'react'
import { overlayOpen } from '@floti/ui'
import { desktop } from '../bridge'
import { eachWindow } from './flotiWindows'

/** Hears a key pressed in Floti's window or a panel's before anything in that window does. */
export function useWindowKeys(onKeyDown: (event: KeyboardEvent, view: Window) => void): void {
  const latest = useRef(onKeyDown)
  useLayoutEffect(() => {
    latest.current = onKeyDown
  })
  useEffect(
    () =>
      eachWindow((view) => {
        const hear = (event: KeyboardEvent): void => latest.current(event, view)
        view.addEventListener('keydown', hear, { capture: true })
        return () => view.removeEventListener('keydown', hear, { capture: true })
      }),
    []
  )
}

/** Whether something is open that has the keys to itself, in the window a key was pressed in or in Floti's. */
export const keysTaken = (view: Window): boolean => overlayOpen(view) || overlayOpen()

/** Brings Floti's window to the front, for what is drawn there and was asked for in a panel's. */
export function comeHome(view: Window): void {
  if (view !== window) desktop.send('panelWindow:show', { name: null })
}
