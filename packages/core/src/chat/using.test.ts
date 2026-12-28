import { expect, it } from 'vitest'
import { contextFacts, modelName } from './using'

it.each([
  ['claude-opus-5-6', 'Opus 5.6'],
  ['claude-sonnet-5', 'Sonnet 5'],
  ['claude-haiku-4-5-20251001', 'Haiku 4.5'],
  ['claude-opus-4-6[1m]', 'Opus 4.6'],
  ['us.anthropic.claude-opus-4-5-20251101-v1:0', 'Opus 4.5'],
  ['claude-sonnet-4@20250514', 'Sonnet 4'],
  ['gpt-5.4-codex', 'gpt-5.4-codex'],
  ['claude-3-5-sonnet-20241022', 'claude-3-5-sonnet-20241022']
])('calls %s %s', (id, name) => {
  expect(modelName(id)).toBe(name)
})

it('says how full a context of a known size is, louder as it fills', () => {
  const at = (tokens: number) => contextFacts({ context: { tokens, window: 200_000 } })
  expect(at(124_000)).toEqual({ says: 'Context 62%', tone: 'quiet' })
  expect(at(160_000)).toEqual({ says: 'Context 80%', tone: 'warn' })
  expect(at(180_000)).toEqual({ says: 'Context 90%', tone: 'danger' })
  expect(at(210_000)).toEqual({ says: 'Context 100%', tone: 'danger' })
})

it('says the tokens where the size is not known, never a share, and nothing where neither is', () => {
  const at = (tokens: number) => contextFacts({ context: { tokens } })?.says
  expect([at(840), at(84_200), at(999_700), at(1_240_000)]).toEqual(['Context 840', 'Context 84k', 'Context 1M', 'Context 1.2M'])
  expect(contextFacts({ model: 'claude-opus-5' })).toBeNull()
  expect(contextFacts(null)).toBeNull()
})
