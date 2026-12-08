import { describe, expect, it } from 'vitest'
import { sessionGivenName, sessionLabel } from './types'

describe('sessionLabel', () => {
  const titled = { name: 'floti', label: null, title: 'Tabs: show the agent title' }

  it('is the name a person gave it, over its agent title', () => {
    expect(sessionLabel({ ...titled, label: 'Tab titles' })).toBe('Tab titles')
  })

  it('is its agent title when nobody named it', () => {
    expect(sessionLabel(titled)).toBe('Tabs: show the agent title')
  })

  it('is its name with neither', () => {
    expect(sessionLabel({ name: 'floti', label: null })).toBe('floti')
    expect(sessionLabel({ name: 'floti', label: null, title: '' })).toBe('floti')
  })

  it('keeps the name a parent gave its child, over the child agent title', () => {
    expect(sessionLabel({ ...titled, name: 'reviewer', parentId: 4 })).toBe('reviewer')
    expect(sessionLabel({ ...titled, name: 'reviewer', parentId: 4, label: 'second look' })).toBe('second look')
  })

  it('treats a child whose parent is unknown or absent as nobody’s child', () => {
    expect(sessionLabel({ ...titled, parentId: null })).toBe('Tabs: show the agent title')
  })
})

describe('sessionGivenName', () => {
  it('leaves the agent title out', () => {
    expect(sessionGivenName({ name: 'floti', label: null })).toBe('floti')
    expect(sessionGivenName({ name: 'floti', label: 'Tab titles' })).toBe('Tab titles')
  })
})
