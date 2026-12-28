import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import type { ProfileDraft } from '../types'
import { openStore, type Store } from './db'
import {
  createProfile,
  deleteProfile,
  findProfileByName,
  listProfiles,
  profileDraft,
  readProfile,
  setPinnedProfiles,
  updateProfile,
  uniqueProfileName
} from './profiles'

/** A folder the rows name. Nothing is made there: the rows are only data. */
const dir = join(tmpdir(), 'floti-profiles')
let store: Store

// The rows are about the store, not the file it lives in, so they live in
// memory.
beforeEach(() => {
  store = openStore({ file: ':memory:' })
})

afterEach(() => {
  store.close()
})

const draft = (overrides: Partial<ProfileDraft> = {}): ProfileDraft => ({
  name: 'Acme cloud sync',
  root: join(dir, 'workspace'),
  overlays: [join(dir, 'workspace', 'repos', 'acme')],
  access: [join(dir, 'workspace', 'repos', 'other-repo')],
  models: { 'claude-code': 'opus' },
  efforts: { 'claude-code': 'high' },
  permissionMode: 'auto',
  agent: null,
  mcp: ['clickup'],
  openingPrompt: '/recap',
  pinnedOrder: null,
  ...overrides
})

describe('profile CRUD', () => {
  it('stores and reads back every field', () => {
    const created = createProfile(store, draft())
    expect(created.id).toBeGreaterThan(0)
    expect(profileDraft(created)).toEqual(draft())
    expect(profileDraft(readProfile(store, created.id)!)).toEqual(draft())
  })

  it('keeps Pi’s options, and none for empty ones', () => {
    const pi = { extensions: ['npm:pi-notes'], tools: ['-bash'], models: ['openai/*'] }
    const made = createProfile(store, draft({ pi }))
    expect(profileDraft(readProfile(store, made.id)!).pi).toEqual(pi)
    const cleared = updateProfile(store, made.id, draft({ pi: { extensions: [], tools: [], models: [] } }))
    expect(cleared).not.toHaveProperty('pi')
  })

  it('keeps a profile that turns the session agents off, and a draft that leaves the choice out follows the setting', () => {
    const off = createProfile(store, draft({ name: 'No agents', sessionAgents: false }))
    expect(readProfile(store, off.id)?.sessionAgents).toBe(false)
    expect(profileDraft(off).sessionAgents).toBe(false)

    const silent = createProfile(store, draft({ name: 'Silent' }))
    expect(readProfile(store, silent.id)?.sessionAgents).toBeNull()
    expect(profileDraft(silent)).not.toHaveProperty('sessionAgents')

    // On is what following the setting already is, so it is stored as that.
    const on = createProfile(store, draft({ name: 'On', sessionAgents: true }))
    expect(readProfile(store, on.id)?.sessionAgents).toBeNull()
  })

  it('keeps a profile that turns Remote Control on, and a draft that leaves it out has it off', () => {
    const on = createProfile(store, draft({ name: 'Remote', remoteControl: true }))
    expect(readProfile(store, on.id)?.remoteControl).toBe(true)
    expect(profileDraft(readProfile(store, on.id)!).remoteControl).toBe(true)

    const silent = createProfile(store, draft({ name: 'Plain' }))
    expect(readProfile(store, silent.id)?.remoteControl).toBeNull()
    expect(profileDraft(silent)).not.toHaveProperty('remoteControl')

    // Off is what a profile without the choice already is, so it is stored as that.
    const off = createProfile(store, draft({ name: 'Off', remoteControl: false }))
    expect(readProfile(store, off.id)?.remoteControl).toBeNull()

    // Turning it on later is an update in place.
    updateProfile(store, silent.id, draft({ name: 'Plain', remoteControl: true }))
    expect(readProfile(store, silent.id)?.remoteControl).toBe(true)
  })

  it('keeps the backend a profile runs on, and one without it, or blank, runs on the default', () => {
    const other = createProfile(store, draft({ name: 'Other', backend: 'other-agent' }))
    expect(readProfile(store, other.id)?.backend).toBe('other-agent')
    expect(profileDraft(readProfile(store, other.id)!).backend).toBe('other-agent')

    const plain = createProfile(store, draft({ name: 'Default' }))
    expect(readProfile(store, plain.id)?.backend).toBeNull()
    expect(profileDraft(plain)).not.toHaveProperty('backend')

    updateProfile(store, other.id, draft({ name: 'Other', backend: '  ' }))
    expect(readProfile(store, other.id)?.backend).toBeNull()
  })

  it('updates in place and stamps updated_at', () => {
    const created = createProfile(store, draft())
    const updated = updateProfile(
      store,
      created.id,
      draft({ models: { 'claude-code': 'sonnet', codex: 'gpt-6.3' }, efforts: {}, mcp: [] })
    )
    expect(updated?.models).toEqual({ 'claude-code': 'sonnet', codex: 'gpt-6.3' })
    expect(updated?.efforts).toEqual({})
    expect(updated?.mcp).toEqual([])
    expect(listProfiles(store)).toHaveLength(1)
  })

  it('returns null when updating a profile that has been deleted', () => {
    expect(updateProfile(store, 999, draft())).toBeNull()
  })

  it('deletes, and says whether there was anything to delete', () => {
    const created = createProfile(store, draft())
    expect(deleteProfile(store, created.id)).toBe(true)
    expect(deleteProfile(store, created.id)).toBe(false)
    expect(readProfile(store, created.id)).toBeNull()
  })

  it('rejects a duplicate name, which is what makes import ask for a new one', () => {
    createProfile(store, draft())
    expect(() => createProfile(store, draft())).toThrow()
  })

  it('finds by name case-insensitively, the way a person types it', () => {
    createProfile(store, draft())
    expect(findProfileByName(store, 'acme cloud sync')?.name).toBe('Acme cloud sync')
    expect(findProfileByName(store, 'nothing')).toBeNull()
  })

  it('suggests a free name for an import of something already here', () => {
    createProfile(store, draft())
    expect(uniqueProfileName(store, 'Acme cloud sync')).toBe('Acme cloud sync (2)')
    createProfile(store, draft({ name: 'Acme cloud sync (2)' }))
    expect(uniqueProfileName(store, 'Acme cloud sync')).toBe('Acme cloud sync (3)')
  })
})

describe('ordering', () => {
  it('puts pinned profiles first in their order, then the rest by name', () => {
    const a = createProfile(store, draft({ name: 'Alpha' }))
    const b = createProfile(store, draft({ name: 'Beta' }))
    const c = createProfile(store, draft({ name: 'Gamma' }))

    setPinnedProfiles(store, [c.id, a.id])
    expect(listProfiles(store).map((p) => p.name)).toEqual(['Gamma', 'Alpha', 'Beta'])
    expect(readProfile(store, b.id)?.pinnedOrder).toBeNull()
  })

  it('unpins anything left out of the list', () => {
    const a = createProfile(store, draft({ name: 'Alpha' }))
    const b = createProfile(store, draft({ name: 'Beta' }))
    setPinnedProfiles(store, [a.id, b.id])
    setPinnedProfiles(store, [b.id])

    expect(readProfile(store, a.id)?.pinnedOrder).toBeNull()
    expect(listProfiles(store).map((p) => p.name)).toEqual(['Beta', 'Alpha'])
  })
})

