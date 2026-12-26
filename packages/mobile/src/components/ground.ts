import { createContext, use } from 'react'
import { useTheme } from '../theme'

/** Whether what is in it stands on a sheet, and not on the page. */
export const OnSheet = createContext(false)

/** The fill of what is written in or copied from: it is seen on what it stands on. */
export function useWellFill(): string {
  const { fills } = useTheme()
  return use(OnSheet) ? fills.sunken : fills.faint
}
