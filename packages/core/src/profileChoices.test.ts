import { describe, expect, it } from 'vitest'
import { entryFor, profileBackend, profileChoices, withEntry } from './profileChoices'

describe('a profile’s choices by backend', () => {
  const profile = {
    models: { 'claude-code': 'opus', Codex: 'gpt-6.3', other: '  ' },
    efforts: { codex: 'ultra' as const }
  }

  it('gives a backend its own model and effort and never another’s', () => {
    expect(profileChoices(profile, 'claude-code')).toEqual({ model: 'opus', effort: null })
    expect(profileChoices(profile, 'codex')).toEqual({ model: 'gpt-6.3', effort: 'ultra' })
    // A blank model is none, and a backend with no entry has none.
    expect(profileChoices(profile, 'other')).toEqual({ model: null, effort: null })
    expect(profileChoices(profile, 'gemini')).toEqual({ model: null, effort: null })
    expect(profileChoices(null, 'codex')).toEqual({ model: null, effort: null })
    expect(profileChoices(profile, null)).toEqual({ model: null, effort: null })
  })

  it('compares backend ids without case', () => {
    expect(entryFor({ Codex: 1 }, 'codex')).toBe(1)
    expect(entryFor({ codex: 1 }, 'claude-code')).toBeUndefined()
  })

  it('sets or clears one backend’s entry and keeps the others', () => {
    const models = { 'claude-code': 'opus', Codex: 'gpt-6.3' }
    expect(withEntry(models, 'codex', 'gpt-6-luna')).toEqual({ 'claude-code': 'opus', codex: 'gpt-6-luna' })
    expect(withEntry(models, 'claude-code', null)).toEqual({ Codex: 'gpt-6.3' })
    expect(models).toEqual({ 'claude-code': 'opus', Codex: 'gpt-6.3' })
  })

  it('counts a profile that names no backend as Claude Code’s', () => {
    expect(profileBackend({ backend: null })).toBe('claude-code')
    expect(profileBackend({ backend: '  ' })).toBe('claude-code')
    expect(profileBackend({})).toBe('claude-code')
    expect(profileBackend({ backend: 'codex' })).toBe('codex')
  })
})
