import { expect, it } from 'vitest'
import { type HostLinks, pathOf } from './noteLinks'

const NOTE = 'C:\\v\\notes\\a.md'
const link = (target: string, isWiki = false) => ({ target, place: null, isWiki })

it('goes where the host says, and to nothing where it found nothing', () => {
  const links: HostLinks = [
    { target: 'b', label: 'b', heading: null, resolved: 'C:\\v\\b.md' },
    { target: 'gone.md', label: 'Gone', heading: null, resolved: null }
  ]
  expect(pathOf(link('b', true), NOTE, links)).toBe('C:\\v\\b.md')
  expect(pathOf(link('gone.md'), NOTE, links)).toBeNull()
  expect(pathOf(link('', true), NOTE, links)).toBe(NOTE)
})

it('takes a path from the note’s folder where the host did not answer for it, and guesses no name', () => {
  expect(pathOf(link('../b c.md'), NOTE, null)).toBe('C:\\v\\b c.md')
  expect(pathOf(link('b', true), NOTE, null)).toBeNull()
})
