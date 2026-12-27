import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import type { KeptArtifact } from '@floti/core/types'
import { beforeEach, expect, it, vi } from 'vitest'
import { ArtifactGrid, type GridArtifact } from './ArtifactGrid'

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn()
})

const tile = (id: string, title: string, day: number, patch: Partial<KeptArtifact> = {}, host: string | null = null): GridArtifact => ({
  key: `${host ?? ''}/${id}`,
  host,
  picture: null,
  isPublic: false,
  artifact: {
    id,
    title,
    summary: `About ${title}`,
    kind: 'html',
    version: 1,
    session: 7,
    sessionTitle: 'CI cache',
    backend: 'codex',
    createdAt: `2026-12-0${String(day)}T10:00:00Z`,
    updatedAt: `2026-12-0${String(day)}T10:00:00Z`,
    picture: false,
    ...patch
  }
})
const TILES = [tile('a', 'Build times', 3), tile('b', 'API map', 5, { sessionTitle: null }, 'build-box'), tile('c', 'Costs', 1)]
const setup = (artifacts: readonly GridArtifact[] | null = TILES, unknownOn: readonly string[] = []) => {
  const onShown = vi.fn()
  const onOpen = vi.fn()
  render(<ArtifactGrid artifacts={artifacts} unknownOn={unknownOn} onShown={onShown} onOpen={onOpen} />)
  return { onShown, onOpen, user: userEvent.setup() }
}
const titles = (): (string | null)[] =>
  within(screen.getByRole('list', { name: 'Artifacts' }))
    .getAllByRole('listitem')
    .map((item) => item.getAttribute('data-artifact'))

it('shows the newest first, in another order when one is picked, and opens the one clicked', async () => {
  const { user, onOpen } = setup()
  expect(titles()).toEqual(['b', 'a', 'c'])
  expect(screen.getByText('Codex · CI cache', { selector: '[data-artifact="a"] *' })).toBeTruthy()
  expect(screen.getByText('Codex · build-box')).toBeTruthy()
  await user.click(screen.getByRole('button', { name: 'Newest first' }))
  await user.click(screen.getByRole('option', { name: 'Oldest first' }))
  expect(titles()).toEqual(['c', 'a', 'b'])
  await user.click(screen.getByRole('button', { name: /Costs/ }))
  expect(onOpen).toHaveBeenCalledExactlyOnceWith('/c')
})

it('marks the public ones', () => {
  setup([TILES[0]!, { ...TILES[1]!, isPublic: true }])
  expect(screen.getByRole('button', { name: /API map/ }).textContent).toContain('Public')
  expect(screen.getByRole('button', { name: /Build times/ }).textContent).not.toContain('Public')
})

it('finds by every word, in the title, the summary, the session and the host', async () => {
  const { user } = setup()
  const search = screen.getByRole('textbox', { name: 'Find artifact' })
  await user.type(search, 'cache build')
  expect(titles()).toEqual(['a'])
  await user.clear(search)
  await user.type(search, 'build-box')
  expect(titles()).toEqual(['b'])
  await user.type(search, ' nothing')
  expect(screen.getByText('No match.')).toBeTruthy()
})

it('asks for the picture of a version that has one, and shows its words until it is here', () => {
  const drawn = tile('d', 'Drawn', 4, { picture: true })
  const { onShown } = setup([TILES[0]!, drawn, { ...tile('e', 'Here', 2, { picture: true }), picture: 'data:image/jpeg;base64,AA==' }])
  expect(onShown.mock.calls.map(([key]) => key as string).sort()).toEqual(['/d', '/e'])
  expect(document.querySelector('[data-artifact="d"] [data-artifact-words]')?.textContent).toContain('About Drawn')
  expect(document.querySelector('[data-artifact="e"] img')?.getAttribute('src')).toBe('data:image/jpeg;base64,AA==')
})

it('tells apart artifacts on their way, unknown ones and none', () => {
  setup(null)
  expect(screen.getByText('Loading artifacts…')).toBeTruthy()
  setup(null, ['This PC'])
  expect(screen.getByText('Artifacts are unknown on This PC')).toBeTruthy()
  setup([])
  expect(screen.getByText('No artifacts yet')).toBeTruthy()
  setup([], ['build-box'])
  expect(screen.getByText('Unknown on build-box')).toBeTruthy()
})
