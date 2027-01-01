import type { AppSettings, LocalModelOptions, LocalModelsState } from '@floti/core/types'

/** The settings a computer keeps of its local models. */
export type LocalModelSettings = Pick<AppSettings, 'localModelFolders' | 'localModelCard' | 'localModelMemoryLimit' | 'localModelProgramFolder' | 'localModelProgram' | 'localModelServers' | 'localModelPreset'>

/** What Settings > Programs > Local models shows of the picked computer, and what it asks of it. */
export interface LocalModelsData {
  state: LocalModelsState
  values: LocalModelSettings
  /** Why the last thing asked for was not done. */
  problem: string | null
  /** Looks at the computer and its folders again. */
  onLook: () => void
  onDownload: () => void
  onStopDownload: () => void
  onRemoveProgram: () => void
  onUnload: (id: string) => void
  /** Sets how a model is run; null for all automatic. */
  onSetOptions: (id: string, options: LocalModelOptions | null) => void
  /** Writes settings of that computer; resolves with why it refused, or null. */
  onChange: (patch: Partial<LocalModelSettings>) => Promise<string | null>
  /**
   * Has that computer use the llama.cpp at `path`, the program or a folder it
   * is in; resolves with why it refused, or null. The page says why where it
   * was asked.
   */
  onLocate: (path: string) => Promise<string | null>
  /** This PC's folder picker; absent for a host on another computer, where a path is typed. */
  onChooseFolder?: ((title: string) => Promise<string | null>) | undefined
  /** Its file picker, where there is the folder's. */
  onChooseFile?: ((title: string) => Promise<string | null>) | undefined
}
