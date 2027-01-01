import { vi } from 'vitest'
import type { LocalModel, LocalModelsState } from '@floti/core/types'
import type { LocalModelsData } from './localModelsData'

/** Made-up models and a made-up computer, for the Local models page and the search. */

export const localModel = (id: string, name: string, patch: Partial<LocalModel> = {}): LocalModel => ({
  id,
  name,
  quantization: 'Q4_K_M',
  bytes: 5_100_000_000,
  fit: 'card',
  standing: 'unloaded',
  contextMax: 131_072,
  options: null,
  ...patch
})

export const LOCAL_STATE: LocalModelsState = {
  program: { standing: { kind: 'ready' }, own: false, located: false, lost: false, bytes: 700_000_000, here: 700_000_000, folder: 'C:\\floti\\llama', version: 'b100' },
  computer: {
    cards: [{ id: 'gpu-0', name: 'Example Card', bytes: 16 * 1024 ** 3 }],
    cardKnown: true,
    card: 'gpu-0',
    memory: 32 * 1024 ** 3,
    memoryLimit: null
  },
  models: [
    localModel('finch', 'Finch Code 8B', { standing: 'loaded' }),
    localModel('oriole', 'Oriole 90B', { bytes: 55_000_000_000, fit: 'tooBig' })
  ],
  folders: [
    { path: 'C:\\shared\\models', name: 'LM Studio', own: false, models: 2, readable: true },
    { path: 'D:\\gone', name: 'gone', own: true, models: 0, readable: false }
  ],
  servers: [
    { name: 'Ollama', address: 'http://127.0.0.1:11434', own: false, models: 1, standing: 'answers' },
    { name: '10.0.0.4:8000', address: 'http://10.0.0.4:8000', own: true, models: 0, standing: 'silent' }
  ],
  preset: { path: null, own: false, problem: null },
  partial: false,
  looking: false
}

export function localModels(patch: Partial<LocalModelsData> = {}): LocalModelsData {
  return {
    state: LOCAL_STATE,
    values: { localModelFolders: ['D:\\gone'], localModelCard: 'automatic', localModelMemoryLimit: null, localModelProgramFolder: null, localModelProgram: null, localModelServers: ['http://10.0.0.4:8000'], localModelPreset: null },
    problem: null,
    onLook: vi.fn(),
    onDownload: vi.fn(),
    onStopDownload: vi.fn(),
    onRemoveProgram: vi.fn(),
    onUnload: vi.fn(),
    onSetOptions: vi.fn(),
    onChange: vi.fn(async () => null),
    onLocate: vi.fn(async () => null),
    onChooseFolder: vi.fn(async () => 'C:\\more models'),
    onChooseFile: vi.fn(async () => 'C:\\llama\\models.ini'),
    ...patch
  }
}
