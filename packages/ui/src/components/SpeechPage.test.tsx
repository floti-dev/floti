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

type Standing = SpeechStands['standing']
const READY: Standing = { kind: 'ready' }
const IMPROVED = 2_793_000_000
const improved = (standing: Standing, here = 0, note: string | null = null): SpeechStands => ({ standing, bytes: standing.kind === 'unavailable' ? 0 : IMPROVED, here, note })

function show(standing: Standing, here = 0, more: Partial<SpeechPageProps> = {}) {
  const did = { onTurnOn: vi.fn(), onTurnOff: vi.fn(), onMicrophone: vi.fn(), onWords: vi.fn() }
  render(
    <SpeechPage
      speech={{ standing, bytes: BYTES, here }}
      improved={improved({ kind: 'off' })}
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
const toggle = (name = 'Basic dictation'): HTMLElement => screen.getByRole('switch', { name })
const press = (name: string): Promise<void> => userEvent.click(screen.getByRole('button', { name }))

it('is off with its size, and asks before it downloads', async () => {
  const { onTurnOn } = show({ kind: 'off' })
  screen.getByText('672 MB')
  expect(screen.queryByRole('region', { name: 'Custom words' })).toBeNull()
  expect(screen.queryByRole('switch', { name: 'Improved dictation' })).toBeNull()
  await userEvent.click(toggle())
  within(screen.getByRole('dialog', { name: 'Turn on Basic dictation' })).getByText('This downloads the model (672 MB).')
  await press('Cancel')
  expect(screen.queryByRole('dialog')).toBeNull()
  expect(onTurnOn).not.toHaveBeenCalled()
  await userEvent.click(toggle())
  await press('Download')
  expect(onTurnOn).toHaveBeenCalledExactlyOnceWith('speech')
  expect(screen.queryByRole('dialog')).toBeNull()
})

it('turns on without a question where its model is here', async () => {
  const { onTurnOn } = show({ kind: 'off' }, BYTES)
  await userEvent.click(toggle())
  expect(onTurnOn).toHaveBeenCalledExactlyOnceWith('speech')
})

it('asks whether to remove what is here as it is turned off, with Improved dictation’s', async () => {
  const { onTurnOff } = show(READY, BYTES, { improved: improved(READY, IMPROVED) })
  await userEvent.click(toggle())
  within(screen.getByRole('dialog', { name: 'Turn off Basic dictation' })).getByText('Remove the models too? That frees 3.5 GB.')
  await press('Close')
  await userEvent.click(toggle())
  await userEvent.keyboard('{Escape}')
  expect(onTurnOff).not.toHaveBeenCalled()
  await userEvent.click(toggle())
  await press('Keep')
  expect(onTurnOff).toHaveBeenLastCalledWith('speech', false)
  await userEvent.click(toggle('Improved dictation'))
  within(screen.getByRole('dialog', { name: 'Turn off Improved dictation' })).getByText('Remove the model too? That frees 2.8 GB.')
  await press('Remove')
  expect(onTurnOff).toHaveBeenLastCalledWith('cleanup', true)
})

it('shows how far the download is, which turning it off stops', async () => {
  const { onTurnOff } = show({ kind: 'downloading' })
  screen.getByText('0 of 672 MB')
  await userEvent.click(toggle())
  expect(onTurnOff).toHaveBeenCalledExactlyOnceWith('speech', false)
})

it('says why it is not there, and tries again', async () => {
  const { onTurnOn } = show({ kind: 'failed', why: 'The disk is full.' })
  expect(screen.getByRole('alert').textContent).toBe('The disk is full.')
  await press('Try again')
  expect(onTurnOn).toHaveBeenCalledExactlyOnceWith('speech')
})

it('has the key and the microphone once it is on', async () => {
  const { onMicrophone } = show(READY, BYTES)
  screen.getByRole('button', { name: 'Right Ctrl' })
  await userEvent.selectOptions(screen.getByLabelText('Microphone'), 'Headset')
  expect(onMicrophone).toHaveBeenCalledExactlyOnceWith('Headset')
})

it('has Improved dictation under it, with its size, its download and what went wrong', async () => {
  const { onTurnOn } = show(READY, BYTES, { problem: { part: 'cleanup', why: 'The host is away.' } })
  screen.getByText('Better quality. Takes slightly longer and uses slightly more resources.')
  screen.getByText('2.8 GB')
  expect(screen.getByRole('alert').textContent).toBe('The host is away.')
  await userEvent.click(toggle('Improved dictation'))
  within(screen.getByRole('dialog', { name: 'Turn on Improved dictation' })).getByText('This downloads the model (2.8 GB).')
  await press('Download')
  expect(onTurnOn).toHaveBeenCalledExactlyOnceWith('cleanup')
})

it('says why Improved dictation is not to be had here', () => {
  show(READY, BYTES, { improved: improved({ kind: 'unavailable' }, 0, 'This computer has too little memory for it.') })
  screen.getByText('This computer has too little memory for it.')
  expect((toggle('Improved dictation') as HTMLButtonElement).disabled).toBe(true)
})

it('has no Improved dictation on a host without it', () => {
  show(READY, BYTES, { improved: null })
  expect(screen.queryByText('Improved dictation')).toBeNull()
})

it('keeps a chosen microphone that is gone in sight', async () => {
  const { onMicrophone } = show({ kind: 'ready' }, BYTES, { microphone: 'Old one' })
  const select = screen.getByLabelText<HTMLSelectElement>('Microphone')
  expect(select.selectedOptions[0]?.textContent).toBe('Old one, not connected')
  await userEvent.selectOptions(select, 'System default')
  expect(onMicrophone).toHaveBeenCalledExactlyOnceWith(null)
})

it('keeps custom words, what each sounds like and its meaning', async () => {
  const { onWords } = show(READY, BYTES, { improved: improved(READY, IMPROVED) })
  const list = screen.getByRole('list', { name: 'Custom words' })
  expect(within(list).getAllByRole('listitem').map((row) => [...row.querySelectorAll('span')].map((each) => each.textContent))).toEqual([
    ['Floti', 'floaty, flow tea', 'This app'],
    ['shop-api', '', '']
  ])
  await userEvent.type(screen.getByLabelText('Word'), ' Trackr ')
  await userEvent.type(screen.getByLabelText('Sounds like'), 'tracker, , track her,tracker')
  await userEvent.click(screen.getByRole('button', { name: 'Add' }))
  expect(onWords).toHaveBeenLastCalledWith([...WORDS, { word: 'Trackr', heard: ['tracker', 'track her'], what: null }])
  expect(screen.getByLabelText<HTMLInputElement>('Word').value).toBe('')
  // Added again it takes the place of the last, by Enter as well.
  await userEvent.type(screen.getByLabelText('Word'), 'Floti{Enter}')
  expect(onWords).toHaveBeenLastCalledWith([WORDS[1], { word: 'Floti', heard: [], what: null }])
  await userEvent.click(screen.getByRole('button', { name: 'Remove shop-api' }))
  expect(onWords).toHaveBeenLastCalledWith([WORDS[0]])
})

it('shows no meaning without Improved dictation, and keeps those there are', async () => {
  const { onWords } = show(READY, BYTES)
  expect(screen.queryByText('Meaning')).toBeNull()
  expect(screen.queryByText('This app')).toBeNull()
  expect(screen.queryByLabelText('Meaning')).toBeNull()
  await userEvent.type(screen.getByLabelText('Word'), 'Floti')
  await userEvent.type(screen.getByLabelText('Sounds like'), 'floating{Enter}')
  expect(onWords).toHaveBeenLastCalledWith([WORDS[1], { word: 'Floti', heard: ['floating'], what: 'This app' }])
})

it('says so where this computer cannot run it', () => {
  show({ kind: 'unavailable' })
  screen.getByText('Speech dictation does not run on this PC.')
  expect(screen.queryByRole('switch')).toBeNull()
})
