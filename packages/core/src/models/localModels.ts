/**
 * Local models as a host tells of them on `localModels:status` (protocol 4.48,
 * `channels/local_models.rs`), and the words and sizes both clients show of
 * them.
 */
import type { LocalModelFit, LocalModelsState as ToldOfLocalModels } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { downloadSize } from '../speech/size'
import { LOCAL_MODEL_PREFIX, type ListedLocal } from './modelList'

export type {
  LocalModel,
  LocalModelCard,
  LocalModelComputer,
  LocalModelFit,
  LocalModelFolder,
  LocalModelOptions,
  LocalModelPreset,
  LocalModelProgram,
  LocalModelServer
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'

/** What a host says of its local models. One of an earlier version than 4.50 says nothing of servers or a preset file, and takes none. */
export type LocalModelsState = Omit<ToldOfLocalModels, 'servers' | 'preset'> & Partial<Pick<ToldOfLocalModels, 'servers' | 'preset'>>

/** Where a model would run, as it is said beside its name. */
export const LOCAL_MODEL_FIT: Readonly<Record<LocalModelFit, string>> = {
  card: 'Fits your card',
  partly: 'Partly in memory',
  tooBig: 'Too big',
  unknown: 'Fit unknown'
}

/** How many minutes a model stays loaded where nobody set another number (`KEEP_LOADED_MINUTES` of the protocol). */
export const LOCAL_MODEL_KEEP_MINUTES = 10

/** `5.1 GB`, `55 GB`: a model's files, counted as a download is. */
export const localModelSize = (bytes: number): string => downloadSize(bytes).replace('.0 GB', ' GB')

/** `16 GB`: a card's or a computer's memory, in the units memory is sold in. */
export const installedMemory = (bytes: number): string =>
  bytes < 1024 ** 3 ? `${String(Math.round(bytes / 1024 ** 2))} MB` : `${String(Math.round(bytes / 1024 ** 3))} GB`

/** Whether `model`, as a launch names it, waits for llama.cpp to be there: a server of the user's needs none. */
export const needsLlamaCpp = ({ program, models }: LocalModelsState, model: string): boolean =>
  program.standing.kind !== 'ready' && models.find(({ id }) => `${LOCAL_MODEL_PREFIX}${id}` === model)?.server === undefined

/** What a model picker lists of a host's local models. */
export const listedLocalModels = ({ models, looking }: LocalModelsState): ListedLocal => ({
  models: models.map(({ id, name, fit, bytes, server }) => ({ id, name, fit: server ?? LOCAL_MODEL_FIT[fit], ...(bytes > 0 && { size: localModelSize(bytes) }) })),
  looking
})
