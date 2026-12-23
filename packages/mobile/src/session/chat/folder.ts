import { createContext } from 'react'

/** The folder the session on the screen works in, or null where it is not known. */
export const FolderContext = createContext<string | null>(null)
