/**
 * The models a picker lists, on the desktop and the phone: how they are
 * grouped, what a search finds and what may be typed. It imports nothing, so
 * the phone app can take it as it is.
 */

/** What a program's descriptor says of its models. */
export interface ListedModels {
  /** The ids a launch can name, in the program's order. */
  readonly models: readonly string[]
  /** Who provides each model. Absent from a host before protocol 4.39, and for a program that does not say. */
  readonly modelProviders?: { readonly [model: string]: string | undefined }
  /** The user's favorites among them, in their order. Absent as `modelProviders` is. */
  readonly favoriteModels?: readonly string[]
}

/** One row of the picker. */
export interface ModelChoice {
  /** What a launch is given: a whole id, or null for the program's default. */
  readonly model: string | null
  /** The id, without the provider its group is named after. */
  readonly name: string
  readonly provider: string | null
  /** It is what was typed, which the program does not list. */
  readonly typed: boolean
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
}

/** A list of no more models than this, of one provider, is shown plain. */
const SHORT = 8

export const FAVORITES = 'Favorites'
const OTHERS = 'Other models'
const DEFAULT: ModelChoice = { model: null, name: 'Default', provider: null, typed: false }

/** The models of a program in their groups; none for one that lists none, or that is not known. */
export function modelList(program: ListedModels | null): ModelList {
  const ids = [...new Set(program?.models ?? [])]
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

/** What a picker shows for `model` once it is closed. */
export function modelName({ groups }: ModelList, model: string | null): string {
  if (model === null) return DEFAULT.name
  return groups.flatMap(({ choices }) => choices).find((choice) => choice.model === model)?.name ?? model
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
    const kept = choices.filter(({ model, provider }) => {
      const said = `${provider ?? ''} ${model ?? ''}`.toLowerCase()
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
