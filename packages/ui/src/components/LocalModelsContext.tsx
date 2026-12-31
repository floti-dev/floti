import { createContext } from 'react'
import type { LocalModelsState } from '@floti/core/types'

export interface PickerLocalModels {
  /** What the host of the picker says of its local models. */
  readonly state: LocalModelsState
  /** Has the host look again, as models and the servers that have them come and go: a picker opened. */
  readonly onOpen: () => void
  /**
   * Opens the Local models page, where llama.cpp is downloaded. Null where a
   * press would lose what is being edited: the model is then only chosen.
   */
  readonly onSetUp: (() => void) | null
}

/** The local models the model pickers under it offer; null where the host says nothing of them. */
export const LocalModelsContext = createContext<PickerLocalModels | null>(null)
