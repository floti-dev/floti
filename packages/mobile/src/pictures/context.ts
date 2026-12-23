import { createContext } from 'react'
import { Cell } from '../runtime/store'
import type { HostRuntime, Store } from '../runtime/types'

/** The session whose chat it is, for the pictures in it. */
export const PicturesContext = createContext<{ readonly host: HostRuntime; readonly sessionId: number } | null>(null)

/** The keys of the chat's rows that are on the screen. */
export const SeenContext = createContext<Store<ReadonlySet<string>>>(new Cell<ReadonlySet<string>>(new Set()))
