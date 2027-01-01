import { installedMemory, type SettingKey } from '@floti/core/types'
import { Button } from '../Button'
import { Row } from '../SettingsKit'
import type { SettingsPaneProps } from './data'
import type { LocalModelsData } from './localModelsData'
import { labelOf, count, type SettingRow } from './rows'

/** A setting of the Local models page, as the search finds it: its value, and the way to the page. */
const found = (key: SettingKey, names: readonly string[], value: (models: LocalModelsData) => string): SettingRow => ({
  id: key,
  keys: [key],
  page: 'programs',
  group: 'Local models',
  label: labelOf(key),
  names,
  opens: 'local-models',
  place: 'localModels',
  shown: hasLocalModels,
  value: ({ localModels }: SettingsPaneProps) => (localModels === undefined ? null : value(localModels))
})

const hasLocalModels = ({ localModels }: SettingsPaneProps): boolean => localModels !== undefined

/** What Settings > Programs has of local models: the way to their page, and what the page sets. */
export const LOCAL_MODELS_ROWS: readonly SettingRow[] = [
  {
    id: 'localModels',
    keys: [],
    page: 'programs',
    group: 'Local models',
    label: 'Local models',
    names: ['llama.cpp', 'GGUF'],
    shown: hasLocalModels,
    draw: ({ onShowSection }) => (
      <Row label="Local models">
        <Button kind="quiet" className="-mr-2" data-settings-open="local-models" aria-label="Manage local models" onClick={() => onShowSection?.('local-models')}>
          Manage
        </Button>
      </Row>
    )
  },
  found('localModelFolders', ['models'], ({ values }) => count(values.localModelFolders.length, 'folder')),
  found('localModelServers', ['Ollama', 'LM Studio', 'llama.cpp', 'model server'], ({ state }) => count(state.servers?.length ?? 0, 'server')),
  found('localModelCard', ['GPU', 'local models'], ({ state, values }) =>
    values.localModelCard === 'automatic'
      ? 'Automatic'
      : values.localModelCard === 'none'
        ? 'Processor only'
        : (state.computer.cards.find((card) => card.id === values.localModelCard)?.name ?? 'Not found')
  ),
  found('localModelMemoryLimit', ['RAM', 'local models'], ({ values }) =>
    values.localModelMemoryLimit === null ? 'Automatic' : installedMemory(values.localModelMemoryLimit)
  ),
  // With one of the user's own, the folder llama.cpp is in is not the one it would be downloaded to.
  found('localModelProgramFolder', ['download', 'local models'], ({ state, values }) =>
    state.program.own ? (values.localModelProgramFolder ?? 'Default') : state.program.folder
  ),
  found('localModelProgram', ['llama-server', 'local models'], ({ values }) => values.localModelProgram ?? 'Not located'),
  found('localModelPreset', ['ini', 'models-preset', 'local models'], ({ state }) => state.preset?.path ?? 'None')
]
