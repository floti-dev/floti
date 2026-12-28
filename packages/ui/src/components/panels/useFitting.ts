import { useLayoutEffect, useState, type RefObject } from 'react'
import { windowOf } from '../../lib/ownWindow'

/** Which of the things in a row have room, by where they are in it: `widths` are theirs, `more` that of the button for the rest. */
export type Fit = (widths: readonly number[], room: number, more: number) => number[]

/**
 * What of a row has room in it, measured from `measure`, a copy of all of it
 * with the button for the rest at its end. `said` is what decides its widths:
 * null until it is measured, when all of it is drawn.
 */
export function useFitting(row: RefObject<HTMLElement | null>, measure: RefObject<HTMLElement | null>, said: string, fits: Fit): number[] | null {
  const [shown, setShown] = useState<{ said: string; at: number[] } | null>(null)
  useLayoutEffect(() => {
    const [rowElement, copy] = [row.current, measure.current]
    if (rowElement === null || copy === null) return undefined
    const fit = (): void => {
      // Not laid out: there is nothing to go by.
      if (rowElement.clientWidth === 0) return
      const widths = [...copy.children].map((each) => (each as HTMLElement).offsetWidth)
      const at = fits(widths.slice(0, -1), rowElement.clientWidth, widths.at(-1)!)
      setShown((now) => (now?.said === said && now.at.join() === at.join() ? now : { said, at }))
    }
    fit()
    const watch = new (windowOf(rowElement).ResizeObserver)(fit)
    // The copy too: a name is as wide as its font, which may load after it.
    watch.observe(rowElement)
    watch.observe(copy)
    return () => watch.disconnect()
  }, [row, measure, said, fits])
  return shown !== null && shown.said === said ? shown.at : null
}
