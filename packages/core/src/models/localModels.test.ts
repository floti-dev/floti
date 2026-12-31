import { expect, it } from 'vitest'
import { listedLocalModels, type LocalModel, type LocalModelsState, needsLlamaCpp } from './localModels'

const model = (id: string, patch: Partial<LocalModel>): LocalModel => ({
  id,
  name: id,
  quantization: null,
  bytes: 5_100_000_000,
  fit: 'card',
  standing: 'unloaded',
  contextMax: null,
  options: null,
  ...patch
})

const state = (standing: LocalModelsState['program']['standing']): LocalModelsState => ({
  program: { standing, own: false, located: false, lost: false, bytes: 1, here: 0, folder: '/llama', version: null },
  computer: { cards: [], cardKnown: true, card: null, memory: null, memoryLimit: null },
  models: [model('finch', {}), model('ollama/writer', { bytes: 0, fit: 'unknown', server: 'Ollama' })],
  folders: [],
  partial: false,
  looking: false
})

it('names the server that has a model where it says how a file fits, and no size that is not known', () => {
  expect(listedLocalModels(state({ kind: 'ready' })).models).toEqual([
    { id: 'finch', name: 'finch', fit: 'Fits your card', size: '5.1 GB' },
    { id: 'ollama/writer', name: 'ollama/writer', fit: 'Ollama' }
  ])
})

it('waits for llama.cpp with a model of a file alone', () => {
  const missing = state({ kind: 'missing' })
  expect(needsLlamaCpp(missing, 'local/finch')).toBe(true)
  expect(needsLlamaCpp(missing, 'local/gone')).toBe(true)
  expect(needsLlamaCpp(missing, 'local/ollama/writer')).toBe(false)
  expect(needsLlamaCpp(state({ kind: 'ready' }), 'local/finch')).toBe(false)
})
