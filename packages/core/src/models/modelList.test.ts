import { describe, expect, it } from 'vitest'
import { FAVORITES, type ListedModels, type ModelGroup, foldGroups, isHostModel, localModelName, modelList, modelName, modelRows, rowToStartOn } from './modelList'

const SEVERAL: ListedModels = {
  models: ['anthropic/opus', 'openai/gpt', 'anthropic/haiku', 'ollama/qwen2.5-coder:7b', 'router/openai/gpt']
}
const many = (count: number, prefix = 'model-'): string[] => Array.from({ length: count }, (_, at) => `${prefix}${at}`)

const shown = (groups: readonly ModelGroup[]): unknown[] =>
  groups.map(({ name, choices }) => [name, choices.map((choice) => choice.name)])

describe('modelList', () => {
  it('groups by the part before the first slash where every id has one, in the program’s order', () => {
    const list = modelList(SEVERAL)
    expect(list.searchable).toBe(true)
    expect(shown(list.groups)).toEqual([
      ['anthropic', ['opus', 'haiku']],
      ['openai', ['gpt']],
      ['ollama', ['qwen2.5-coder:7b']],
      ['router', ['openai/gpt']]
    ])
    expect(list.groups[2]?.choices[0]?.model).toBe('ollama/qwen2.5-coder:7b')
  })

  it('shows one list with no names where an id has no provider', () => {
    expect(shown(modelList({ models: ['openai/gpt', 'opus'] }).groups)).toEqual([[null, ['openai/gpt', 'opus']]])
    const long = modelList({ models: [...many(9), 'openai/gpt'] })
    expect(long.searchable).toBe(true)
    expect(long.groups.map(({ name }) => name)).toEqual([null])
  })

  it('takes the providers a program names, then the id’s own, and puts the rest under Other models', () => {
    const list = modelList({
      models: ['gemini-pro', 'OpenAI/gpt', 'mystery'],
      modelProviders: { 'gemini-pro': 'Google', 'OpenAI/gpt': 'openai' }
    })
    expect(shown(list.groups)).toEqual([
      ['Google', ['gemini-pro']],
      ['openai', ['gpt']],
      ['Other models', ['mystery']]
    ])
  })

  it('puts the favorites first in their order and once, leaving out one the program does not list', () => {
    const list = modelList({ ...SEVERAL, favoriteModels: ['openai/gpt', 'gone/model', 'anthropic/opus', 'openai/gpt'] })
    expect(shown(list.groups)).toEqual([
      ['Favorites', ['gpt', 'opus']],
      ['anthropic', ['haiku']],
      ['ollama', ['qwen2.5-coder:7b']],
      ['router', ['openai/gpt']]
    ])
    expect(list.groups[0]?.choices.map(({ provider }) => provider)).toEqual(['openai', 'anthropic'])
  })

  it('shows a short list of one provider plain, its favorites first, and a longer one with a search', () => {
    const short = modelList({ models: many(8, 'openai/'), favoriteModels: ['openai/3'] })
    expect(short.searchable).toBe(false)
    expect(short.groups).toHaveLength(1)
    expect(short.groups[0]).toMatchObject({ name: null, choices: [{ name: 'openai/3' }, { name: 'openai/0' }, {}, {}, {}, {}, {}, {}] })
    expect(modelList({ models: many(9) }).searchable).toBe(true)
  })

  it('has nothing for a program that lists none', () => {
    expect(modelList(null)).toEqual({ groups: [], searchable: false })
    expect(modelList({ models: [] })).toEqual({ groups: [], searchable: false })
  })
})

describe('modelName', () => {
  it('leaves the provider out only where the list is grouped by it', () => {
    expect(modelName(modelList(SEVERAL), 'anthropic/opus')).toBe('opus')
    expect(modelName(modelList({ models: ['openai/gpt'] }), 'openai/gpt')).toBe('openai/gpt')
    expect(modelName(modelList(SEVERAL), 'my/own:1b')).toBe('my/own:1b')
    expect(modelName(modelList(SEVERAL), null)).toBe('Default')
  })
})

describe('localModelName', () => {
  it('names a local model, says the id of one that is gone, and leaves any other', () => {
    const models = [{ id: 'finch', name: 'Finch Code 8B' }]
    expect(localModelName('local/finch', models)).toBe('Finch Code 8B')
    expect(localModelName('local/oriole', models)).toBe('oriole')
    expect(localModelName('openai/finch', models)).toBe('openai/finch')
    expect(modelName(modelList(SEVERAL), 'local/oriole')).toBe('oriole')
  })
})

describe('modelRows', () => {
  const list = modelList({ ...SEVERAL, favoriteModels: ['anthropic/opus'] })

  it('starts with Default and a chosen model the program does not list', () => {
    expect(shown(modelRows(list, 'anthropic/haiku', ''))[0]).toEqual([null, ['Default']])
    expect(shown(modelRows(list, 'my/own:1b', ' '))[0]).toEqual([null, ['Default', 'my/own:1b']])
    expect(shown(modelRows(modelList(null), 'mine', ''))).toEqual([[null, ['Default', 'mine']]])
  })

  it('finds the models that have every word typed, in the id or the provider, whatever the case', () => {
    expect(shown(modelRows(list, null, 'ANTHROPIC'))).toEqual([
      ['Favorites', ['opus']],
      ['anthropic', ['haiku']],
      [null, ['Use ANTHROPIC']]
    ])
    expect(shown(modelRows(list, null, '7b qwen'))[0]).toEqual(['ollama', ['qwen2.5-coder:7b']])
    const named = modelList({ models: ['gemini-pro', 'gpt'], modelProviders: { 'gemini-pro': 'Google', gpt: 'OpenAI' } })
    expect(shown(modelRows(named, null, 'google'))[0]).toEqual(['Google', ['gemini-pro']])
  })

  it('offers what is typed whole, and not where it is a listed id', () => {
    expect(modelRows(list, null, ' ollama/llama3.2:3b ')).toEqual([
      { name: null, choices: [{ model: 'ollama/llama3.2:3b', name: 'Use ollama/llama3.2:3b', provider: null, typed: true }] }
    ])
    expect(shown(modelRows(list, null, 'Ollama/qwen2.5-coder:7b'))).toEqual([['ollama', ['qwen2.5-coder:7b']]])
  })
})

describe('rowToStartOn', () => {
  const start = (list: ListedModels, chosen: string | null, typed: string): string | null | undefined =>
    rowToStartOn(modelRows(modelList(list), chosen, typed), chosen, typed)?.model

  it('is the chosen model, and Default for none', () => {
    expect(start(SEVERAL, 'openai/gpt', '')).toBe('openai/gpt')
    expect(start(SEVERAL, 'my/own:1b', '')).toBe('my/own:1b')
    expect(start(SEVERAL, null, '')).toBeNull()
  })

  it('is the model called what is typed before one that only has it in its name', () => {
    const models = ['a/gpt-6-mini', 'a/gpt-6', 'b/other']
    expect(start({ models }, null, 'a/gpt-6')).toBe('a/gpt-6')
    expect(start({ models }, null, 'gpt-6')).toBe('a/gpt-6')
    expect(start({ models }, null, 'gpt')).toBe('a/gpt-6-mini')
    expect(start({ models }, null, 'new/model:1b')).toBe('new/model:1b')
  })
})

describe('modelList with local models', () => {
  const FINCH = { id: 'finch-8b-q4', name: 'Finch Code 8B', fit: 'Fits your card', size: '5.1 GB' }
  const local = { models: [FINCH], looking: false }
  const groups = (list: ReturnType<typeof modelList>): [string | null, string[]][] =>
    list.groups.map(({ name, choices }) => [name, choices.map(({ model }) => model ?? '')])

  it('leaves the program a model of its own that is called as one of them is', () => {
    const program = { models: ['opus', 'local/wren'], localModels: true }
    expect(groups(modelList(program, local))).toEqual([
      ['Account', ['opus', 'local/wren']],
      ['Local', ['local/finch-8b-q4']]
    ])
    expect(isHostModel('local/wren', program, local.models)).toBe(false)
    expect(isHostModel('local/finch-8b-q4', program, local.models)).toBe(true)
    // One that is gone, and one while the host is still looking.
    expect(isHostModel('local/oriole', program)).toBe(true)
    expect(isHostModel('opus', program)).toBe(false)
    expect(isHostModel(null, program)).toBe(false)
  })

  it('puts them under Local after the program’s own, each once', () => {
    const list = modelList({ models: ['opus', 'local/finch-8b-q4'], localModels: true }, local)
    expect(groups(list)).toEqual([
      ['Account', ['opus']],
      ['Local', ['local/finch-8b-q4']]
    ])
    expect(list.searchable).toBe(true)
    expect(modelName(list, 'local/finch-8b-q4')).toBe('Finch Code 8B')
  })

  it('lists them where the program has no models of its own, and finds one by its name', () => {
    const list = modelList({ models: [], localModels: true }, local)
    expect(groups(list)).toEqual([['Local', ['local/finch-8b-q4']]])
    const found = modelRows(list, null, 'finch code')
    expect(rowToStartOn(found, null, 'finch code')?.model).toBe('local/finch-8b-q4')
  })

  it('is the program’s list for a program that takes none, and says it is still looking', () => {
    expect(modelList({ models: ['opus'] }, local)).toEqual(modelList({ models: ['opus'] }))
    const looking = modelList({ models: ['opus'], localModels: true }, { models: [], looking: true })
    expect(looking.looking).toBe(true)
    expect(groups(looking)).toEqual([[null, ['opus']]])
    expect(modelList({ models: ['opus'], localModels: true }, { models: [], looking: false }).looking).toBeUndefined()
  })
})

describe('foldGroups', () => {
  const list = modelList({
    models: [...many(9, 'router/'), ...many(9, 'other/'), ...many(8, 'small/')],
    favoriteModels: ['router/0']
  })
  const folded = (typed = '', chosen: string[] = [], toggled = new Map<string, boolean>()): unknown[] =>
    foldGroups(list, modelRows(list, chosen[0] ?? null, typed), typed, chosen, toggled).map(({ name, open, choices }) => [
      name,
      open,
      choices.length
    ])

  it('closes each provider of more than a short list, and never the favorites or the rows with no heading', () => {
    expect(folded()).toEqual([
      [null, undefined, 1],
      [FAVORITES, undefined, 1],
      ['router', true, 8],
      ['other', false, 9],
      ['small', true, 8]
    ])
  })

  it('opens the provider a chosen model is in, and keeps what was opened and closed', () => {
    expect(folded('', ['other/3'])).toContainEqual(['other', true, 9])
    expect(folded('', ['other/3'], new Map([['other', false], ['small', false]]))).toEqual(
      expect.arrayContaining([
        ['other', false, 9],
        ['small', false, 8]
      ])
    )
  })

  it('folds nothing while something is typed, so a closed provider’s model shows', () => {
    expect(folded('other/5')).toEqual([['other', undefined, 1]])
  })

  it('has nothing to fold with one provider', () => {
    const one = modelList({ models: many(20, 'router/'), favoriteModels: ['router/1'] })
    const groups = foldGroups(one, modelRows(one, null, ''), '', [], new Map())
    expect(groups.every((group) => group.open === undefined)).toBe(true)
  })

  it('counts Local as a provider', () => {
    const local = { models: [{ id: 'finch', name: 'Finch', fit: 'Fits your card', size: '5 GB' }], looking: false }
    const both = modelList({ models: many(9, 'router/'), localModels: true }, local)
    const groups = foldGroups(both, modelRows(both, null, ''), '', [], new Map())
    expect(groups.map(({ name, open }) => [name, open])).toEqual([
      [null, undefined],
      ['router', false],
      ['Local', true]
    ])
  })
})
