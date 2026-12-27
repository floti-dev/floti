import { expect, it } from 'vitest'
import { headingSlug, lineOf, noteLink } from './noteLinks'

it('names the file a link leads to and where in it, and nothing on the web or another computer', () => {
  expect(noteLink('../My%20notes/a.md#The%20end')).toEqual({ target: '../My notes/a.md', place: 'The end', isWiki: false })
  expect(noteLink('/C:/v/a.ts#L12')).toEqual({ target: 'C:/v/a.ts', place: 'L12', isWiki: false })
  expect(noteLink('#why')).toEqual({ target: '', place: 'why', isWiki: false })
  expect(noteLink('100%.md')?.target).toBe('100%.md')
  for (const other of ['', '#', 'mailto:a@example.com', '//server/share/a.md', '%5C%5Cserver%5Ca.md', 'a%00.md']) {
    expect(noteLink(other), other).toBeNull()
  }
})

it('reads a line and a heading out of what is after the #', () => {
  expect([lineOf('L12'), lineOf('L12-L20'), lineOf('Later'), lineOf('L0')]).toEqual([12, 12, null, null])
  expect(headingSlug('The `end`, of_it  all!')).toBe('the-end-ofit-all')
})
