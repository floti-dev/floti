/**
 * The models a picker lists, on the desktop and the phone: how they are
 * grouped, what a search finds and what may be typed. It imports nothing, so
 * the phone app can take it as it is.
 */

/** What a program's descriptor says of its models. */
export interface ListedModels {
  /** The program's id, where a picker asks something of the host by it. */
  readonly id?: string
  /** The ids a launch can name, in the program's order. */
  readonly models: readonly string[]
  /** Who provides each model. Absent from a host before protocol 4.39, and for a program that does not say. */
  readonly modelProviders?: { readonly [model: string]: string | undefined }
  /** The user's favorites among them, in their order. Absent as `modelProviders` is. */
  readonly favoriteModels?: readonly string[]
  /** Whether it runs on the models of the host's computer, which a picker then lists under Local. */
  readonly localModels?: boolean
  /** Whether a provider of models is connected in its own program, which a desktop picker then offers. */
  readonly connectsProviders?: boolean
}

/** One model of the host's computer, as a picker lists it. */
export interface ListedLocalModel {
  /** Its id, without `LOCAL_MODEL_PREFIX`. */
  readonly id: string
  readonly name: string
  /** Where it would run, "Fits your card", or for a model of a server of the user's, the server: "Ollama". */
  readonly fit: string
  /** Its files' size: "5.1 GB". Left out where it is not known. */
  readonly size?: string
}

/** The host's local models, for a program that runs on them. */
export interface ListedLocal {
  readonly models: readonly ListedLocalModel[]
  /** The host has not finished a first look, so none is listed yet. */
  readonly looking: boolean
}

/** What a launch writes before a local model's id (`LOCAL_MODEL_PREFIX` of the protocol). */
export const LOCAL_MODEL_PREFIX = 'local/'

/** One row of the picker. */
export interface ModelChoice {
  /** What a launch is given: a whole id, or null for the program's default. */
  readonly model: string | null
  /** The id, without the provider its group is named after. */
  readonly name: string
  readonly provider: string | null
  /** It is what was typed, which the program does not list. */
  readonly typed: boolean
  /** For a local model: where it would run or the server that has it, and its size. */
  readonly fit?: string
  readonly size?: string
}

export interface ModelGroup {
  /** What stands over its rows, or null for none. */
  readonly name: string | null
  readonly choices: readonly ModelChoice[]
}

export interface ModelList {
  /** The favorites, then each provider's. One group with no name for a short list of one provider. */
  readonly groups: readonly ModelGroup[]
  /** Whether it is long enough, or of enough providers, to be searched. */
  readonly searchable: boolean
  /** Local models are wanted and the host is still looking for them. */
  readonly looking?: boolean
}

/** A list of no more models than this, of one provider, is shown plain. */
const SHORT = 8

export const FAVORITES = 'Favorites'
export const LOCAL_GROUP = 'Local'
const ACCOUNT = 'Account'
const OTHERS = 'Other models'
const DEFAULT: ModelChoice = { model: null, name: 'Default', provider: null, typed: false }

/**
 * The models of a program in their groups; none for one that lists none, or
 * that is not known. A program that runs on local models has the host's after
 * its own, under Local.
 */
export function modelList(program: ListedModels | null, local: ListedLocal | null = null): ModelList {
  if (program?.localModels !== true || local === null) return accountList(program?.models ?? [], program)
  // One of such a name that the host does not have is the program's own.
  const hosts = new Set(local.models.map(({ id }) => `${LOCAL_MODEL_PREFIX}${id}`))
  const own = accountList(
    program.models.filter((id) => !hosts.has(id)),
    program
  )
  if (local.models.length === 0) return local.looking ? { ...own, looking: true } : own
  return {
    groups: [
      ...own.groups.map(({ name, choices }) => ({ name: name ?? ACCOUNT, choices })),
      {
        name: LOCAL_GROUP,
        choices: local.models.map(({ id, name, fit, size }) => ({
          model: `${LOCAL_MODEL_PREFIX}${id}`,
          name,
          provider: LOCAL_GROUP,
          typed: false,
          fit,
          ...(size !== undefined && { size })
        }))
      }
    ],
    searchable: true
  }
}

function accountList(models: readonly string[], program: ListedModels | null): ModelList {
  const ids = [...new Set(models)]
  if (ids.length === 0) return { groups: [], searchable: false }
  const providerOf = providers(ids, program?.modelProviders ?? {})
  const favorites = [...new Set(program?.favoriteModels ?? [])].filter((id) => ids.includes(id))
  const rest = ids.filter((id) => !favorites.includes(id))

  if (ids.length <= SHORT && new Set(ids.map(providerOf)).size === 1) {
    const plain = (id: string): ModelChoice => ({ model: id, name: id, provider: providerOf(id), typed: false })
    return { groups: [{ name: null, choices: [...favorites, ...rest].map(plain) }], searchable: false }
  }

  const choice = (id: string): ModelChoice => {
    const provider = providerOf(id)
    return { model: id, name: withoutProvider(id, provider), provider, typed: false }
  }
  const byProvider = new Map<string | null, ModelChoice[]>()
  for (const each of rest.map(choice)) {
    const group = byProvider.get(each.provider)
    if (group === undefined) byProvider.set(each.provider, [each])
    else group.push(each)
  }
  const alone = favorites.length === 0 && byProvider.size === 1
  return {
    groups: [
      ...(favorites.length > 0 ? [{ name: FAVORITES, choices: favorites.map(choice) }] : []),
      ...[...byProvider].map(([provider, choices]) => ({ name: provider ?? (alone ? null : OTHERS), choices }))
    ],
    searchable: true
  }
}

/**
 * Each model's provider: what the program says, and where it says nothing of
 * any, the part of the id before `/`, while every id has one.
 */
function providers(
  ids: readonly string[],
  told: { readonly [model: string]: string | undefined }
): (id: string) => string | null {
  const said = new Map(ids.map((id) => [id, Object.hasOwn(told, id) ? told[id]?.trim() || null : null]))
  const says = [...said.values()].some((provider) => provider !== null)
  if (!says && !ids.every((id) => prefixOf(id) !== null)) return () => null
  return (id) => said.get(id) ?? prefixOf(id)
}

function prefixOf(id: string): string | null {
  const at = id.indexOf('/')
  return at > 0 && at < id.length - 1 ? id.slice(0, at) : null
}

function withoutProvider(id: string, provider: string | null): string {
  const prefix = prefixOf(id)
  return prefix !== null && prefix.toLowerCase() === provider?.toLowerCase() ? id.slice(prefix.length + 1) : id
}

/**
 * A model's id as it is said: a local one by the name its host has for it, or
 * without `LOCAL_MODEL_PREFIX` where the host has it no longer. Any other is as given.
 */
export function localModelName(model: string, models: readonly { readonly id: string; readonly name: string }[] = []): string {
  if (!model.startsWith(LOCAL_MODEL_PREFIX)) return model
  const id = model.slice(LOCAL_MODEL_PREFIX.length)
  return models.find((each) => each.id === id)?.name ?? id
}

/**
 * Whether `model` is one of the host's computer for a session of `program`. One
 * of such a name that the program lists and the host does not is the program's.
 */
export function isHostModel(
  model: string | null | undefined,
  program: ListedModels | null,
  models: readonly { readonly id: string }[] = []
): boolean {
  if (model?.startsWith(LOCAL_MODEL_PREFIX) !== true) return false
  return program?.models.includes(model) !== true || models.some(({ id }) => `${LOCAL_MODEL_PREFIX}${id}` === model)
}

/** What a picker shows for `model` once it is closed. */
export function modelName({ groups }: ModelList, model: string | null): string {
  if (model === null) return DEFAULT.name
  return groups.flatMap(({ choices }) => choices).find((choice) => choice.model === model)?.name ?? localModelName(model)
}

/**
 * The rows of a picker while `typed` is in its search. With nothing typed:
 * the program's default, the chosen model where the program does not list it,
 * then every group. With something typed: the models that have every word of
 * it in their id or provider, then the text itself, to be used as it is,
 * unless it is a listed id.
 */
export function modelRows({ groups }: ModelList, chosen: string | null, typed: string): readonly ModelGroup[] {
  const all = groups.flatMap(({ choices }) => choices)
  const text = typed.trim()
  if (text === '') {
    const own = chosen !== null && !all.some(({ model }) => model === chosen)
    const first = own ? [DEFAULT, { model: chosen, name: chosen, provider: null, typed: false }] : [DEFAULT]
    return [{ name: null, choices: first }, ...groups]
  }
  const words = text.toLowerCase().split(/\s+/)
  const found = groups.flatMap(({ name, choices }) => {
    const kept = choices.filter(({ model, name: shown, provider }) => {
      // A local model is known by its name, which its id need not say.
      const said = `${provider ?? ''} ${model ?? ''} ${provider === LOCAL_GROUP ? shown : ''}`.toLowerCase()
      return words.every((word) => said.includes(word))
    })
    return kept.length > 0 ? [{ name, choices: kept }] : []
  })
  if (all.some(({ model }) => same(model, text))) return found
  return [...found, { name: null, choices: [{ model: text, name: `Use ${text}`, provider: null, typed: true }] }]
}

/** The row Enter takes: the chosen one, or with something typed the model called that, else the first found. */
export function rowToStartOn(rows: readonly ModelGroup[], chosen: string | null, typed: string): ModelChoice | null {
  const all = rows.flatMap(({ choices }) => choices)
  const text = typed.trim()
  const wanted =
    text === ''
      ? all.find(({ model }) => model === chosen)
      : (all.find(({ model, typed: own }) => !own && same(model, text)) ?? all.find(({ name }) => same(name, text)))
  return wanted ?? all[0] ?? null
}

const same = (a: string | null, b: string): boolean => a?.toLowerCase() === b.toLowerCase()

/** A group as a picker draws it. */
export interface FoldedGroup extends ModelGroup {
  /**
   * For a provider's group that folds, whether it is open. Its `choices` are
   * all of it either way. Absent from a group that never folds.
   */
  readonly open?: boolean
}

/** Whether a group is a provider's: Local's is one, and the favorites and the rows with no heading are not. */
const isProvider = ({ name }: ModelGroup): boolean => name !== null && name !== FAVORITES

/**
 * `rows` of a picker of `list`, with its providers folded where it has two or
 * more. A provider starts open when it has no more models than a short list, or
 * one of those `chosen` as the picker opened; `toggled` holds what the user has
 * opened and closed since. While something is typed nothing folds, so what is
 * found shows.
 */
export function foldGroups(
  list: ModelList,
  rows: readonly ModelGroup[],
  typed: string,
  chosen: readonly string[],
  toggled: ReadonlyMap<string, boolean>
): readonly FoldedGroup[] {
  if (typed.trim() !== '' || list.groups.filter(isProvider).length < 2) return rows
  return rows.map((group) => {
    if (group.name === null || !isProvider(group)) return group
    const open =
      toggled.get(group.name) ??
      (group.choices.length <= SHORT || group.choices.some(({ model }) => model !== null && chosen.includes(model)))
    return { ...group, open }
  })
}
