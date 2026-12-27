import { createContext } from 'react'

/** Goes to a page of the open session, an artifact's at `version`, and says whether it has that page. */
export type GoTo = (key: string, version?: number) => boolean

/** For what is in a page of an open session. Null anywhere else. */
export const GoToContext = createContext<GoTo | null>(null)
