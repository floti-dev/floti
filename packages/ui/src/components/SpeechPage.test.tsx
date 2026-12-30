import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import type { SpeechWord } from '@floti/core/types'
import { SpeechPage, type SpeechPageProps, type SpeechStands } from './SpeechPage'

const BYTES = 671_607_391
const WORDS: SpeechWord[] = [
  { word: 'Floti', heard: ['floaty', 'flow tea'], what: 'This app' },
  { word: 'shop-api', heard: [], what: null }
]

function show(standing: SpeechStands['standing'], here = 0, more: Partial<SpeechPageProps> = {}) {
  const did = { onTurnOn: vi.fn(), onTurnOff: vi.fn(), onMicrophone: vi.fn(), onWords: vi.fn() }
  render(
    <SpeechPage
      speech={{ standing, bytes: BYTES, here }}
      problem={null}
      speechKey={{ value: 'ControlRight', taken: [], onChange: vi.fn(), record: () => Promise.resolve(null), onGiveUp: vi.fn() }}
      microphone={null}
      microphones={['Desk microphone', 'Headset']}
      words={WORDS}
      {...did}
      {...more}
    />
  )
  return did
}
const toggle = (): HTMLElement => screen.getByRole('switch', { name: 'Speech to text' })

it('is off with its size, and nothing to set', async () => {
  const { onTurnOn } = show({ kind: 'off' })
  screen.getByText('672 MB')
  expect(screen.queryByRole('region', { name: 'Own words' })).toBeNull()
  expect(screen.queryByRole('button', { name: 'Remove' })).toBeNull()
  await userEvent.click(toggle())
  expect(onTurnOn).toHaveBeenCalledOnce()
})

it('shows how far the download is, which turning it off stops', async () => {
  const { onTurnOff } = show({ kind: 'downloading' }, 214_000_000)
  screen.getByText('214 of 672 MB')
  await userEvent.click(toggle())
  expect(onTurnOff).toHaveBeenCalledExactlyOnceWith(false)
})

it('says why it is not there, and tries again', async () => {
  const { onTurnOn } = show({ kind: 'failed', why: 'The disk is full.' })
  expect(within(screen.getByRole('alert')).getByText('The disk is full.')).toBeTruthy()
  await userEvent.click(screen.getByRole('button', { name: 'Try again' }))
  expect(onTurnOn).toHaveBeenCalledOnce()
})

it('has the key, the microphone and what was downloaded once it is on', async () => {
  const { onMicrophone, onTurnOff } = show({ kind: 'ready' }, BYTES)
  screen.getByRole('button', { name: 'Right Ctrl' })
  await userEvent.selectOptions(screen.getByLabelText('Microphone'), 'Headset')
  expect(onMicrophone).toHaveBeenCalledExactlyOnceWith('Headset')
  await userEvent.click(screen.getByRole('button', { name: 'Remove' }))
  expect(onTurnOff).toHaveBeenCalledExactlyOnceWith(true)
})

it('keeps a chosen microphone that is gone in sight', async () => {
  const { onMicrophone } = show({ kind: 'ready' }, BYTES, { microphone: 'Old one' })
  const select = screen.getByLabelText<HTMLSelectElement>('Microphone')
  expect(select.selectedOptions[0]?.textContent).toBe('Old one, not connected')
  await userEvent.selectOptions(select, 'System default')
  expect(onMicrophone).toHaveBeenCalledExactlyOnceWith(null)
})

it('keeps the user’s own words, what is heard for each and what it is', async () => {
  const { onWords } = show({ kind: 'ready' }, BYTES)
  const list = screen.getByRole('list', { name: 'Own words' })
  expect(within(list).getAllByRole('listitem').map((row) => [...row.querySelectorAll('span')].map((each) => each.textContent))).toEqual([
    ['Floti', 'floaty, flow tea', 'This app'],
    ['shop-api', '', '']
  ])
  await userEvent.type(screen.getByLabelText('Word'), ' Trackr ')
  await userEvent.type(screen.getByLabelText('Heard as'), 'tracker, , track her,tracker')
  await userEvent.click(screen.getByRole('button', { name: 'Add' }))
  expect(onWords).toHaveBeenLastCalledWith([...WORDS, { word: 'Trackr', heard: ['tracker', 'track her'], what: null }])
  expect(screen.getByLabelText<HTMLInputElement>('Word').value).toBe('')
  // Added again it takes the place of the last, by Enter as well.
  await userEvent.type(screen.getByLabelText('Word'), 'Floti{Enter}')
  expect(onWords).toHaveBeenLastCalledWith([WORDS[1], { word: 'Floti', heard: [], what: null }])
  await userEvent.click(screen.getByRole('button', { name: 'Remove shop-api' }))
  expect(onWords).toHaveBeenLastCalledWith([WORDS[0]])
})

it('says so where this computer cannot run it', () => {
  show({ kind: 'unavailable' })
  screen.getByText('Speech to text does not run on this PC.')
  expect(screen.queryByRole('switch')).toBeNull()
})
