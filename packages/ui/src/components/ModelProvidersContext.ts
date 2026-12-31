import { createContext } from 'react'

export interface PickerProviders {
  /** A model picker opened: its host is asked what there is to choose again. */
  readonly onOpen: () => void
  /**
   * Opens `program`'s own sign-in in a terminal on the host. Null where the
   * terminal would cover, or cost, what is being edited: no row offers it then.
   */
  readonly onConnect: ((program: string) => void) | null
}

/** What the model pickers under it can ask of their host's providers; null where nothing is. */
export const ModelProvidersContext = createContext<PickerProviders | null>(null)
