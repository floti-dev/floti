/**
 * Local models as a host tells of them on `localModels:status` (protocol 4.48,
 * `channels/local_models.rs`), and the words and sizes both clients show of
 * them.
 */
import type { LocalModelFit } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { downloadSize } from '../speech/size'
import type { LocalModelsState } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { ListedLocal } from './modelList'

export type {
  LocalModel,
  LocalModelCard,
  LocalModelComputer,
  LocalModelFit,
  LocalModelFolder,
  LocalModelOptions,
  LocalModelProgram,
  LocalModelsState
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'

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

/** What a model picker lists of a host's local models. */
export const listedLocalModels = ({ models, looking }: LocalModelsState): ListedLocal => ({
  models: models.map(({ id, name, fit, bytes }) => ({ id, name, fit: LOCAL_MODEL_FIT[fit], size: localModelSize(bytes) })),
  looking
})
