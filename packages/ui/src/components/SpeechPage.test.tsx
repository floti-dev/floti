import { cleanup, render, screen, within } from '@testing-library/react'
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

function show(standing: Standing, here = 0, more: Partial<SpeechPageProps> = {}, note: string | null = null) {
  const did = { onTurnOn: vi.fn(), onTurnOff: vi.fn(), onMicrophone: vi.fn(), onWords: vi.fn() }
  render(
    <SpeechPage
      speech={{ standing, bytes: BYTES, here, note }}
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
const toggle = (): HTMLElement => screen.getByRole('switch', { name: 'Speech dictation' })
const press = (name: string): Promise<void> => userEvent.click(screen.getByRole('button', { name }))

it('is off with its size, and asks before it downloads', async () => {
  const { onTurnOn } = show({ kind: 'off' })
  screen.getByText('672 MB')
  expect(screen.queryByRole('region', { name: 'Custom words' })).toBeNull()
  await userEvent.click(toggle())
  within(screen.getByRole('dialog', { name: 'Turn on Speech dictation' })).getByText('This downloads the model (672 MB).')
  await press('Cancel')
  expect(screen.queryByRole('dialog')).toBeNull()
  expect(onTurnOn).not.toHaveBeenCalled()
  await userEvent.click(toggle())
  await press('Download')
  expect(onTurnOn).toHaveBeenCalledOnce()
  expect(screen.queryByRole('dialog')).toBeNull()
})

it('turns on without a question where its model is here', async () => {
  const { onTurnOn } = show({ kind: 'off' }, BYTES)
  await userEvent.click(toggle())
  expect(onTurnOn).toHaveBeenCalledOnce()
})

it('asks whether to remove what is here as it is turned off', async () => {
  const { onTurnOff } = show(READY, BYTES)
  await userEvent.click(toggle())
  within(screen.getByRole('dialog', { name: 'Turn off Speech dictation' })).getByText('Remove the model too? That frees 672 MB.')
  await press('Close')
  await userEvent.click(toggle())
  await userEvent.keyboard('{Escape}')
  expect(onTurnOff).not.toHaveBeenCalled()
  await userEvent.click(toggle())
  await press('Keep')
  expect(onTurnOff).toHaveBeenLastCalledWith(false)
  await userEvent.click(toggle())
  await press('Remove')
  expect(onTurnOff).toHaveBeenLastCalledWith(true)
})

it.each([0, 168_000_000])('asks that without a size while it has older files, with %i of the new', async (here) => {
  const { onTurnOff } = show(READY, here)
  await userEvent.click(toggle())
  within(screen.getByRole('dialog', { name: 'Turn off Speech dictation' })).getByText('Remove the model too?')
  await press('Remove')
  expect(onTurnOff).toHaveBeenCalledExactlyOnceWith(true)
})

it('shows how far the download is, which turning it off stops', async () => {
  const { onTurnOff } = show({ kind: 'downloading' })
  screen.getByText('0 of 672 MB')
  await userEvent.click(toggle())
  expect(onTurnOff).toHaveBeenCalledExactlyOnceWith(false)
})

it('says why it is not there, and tries again', async () => {
  const { onTurnOn } = show({ kind: 'failed', why: 'The disk is full.' })
  expect(screen.getByRole('alert').textContent).toBe('The disk is full.')
  await press('Try again')
  expect(onTurnOn).toHaveBeenCalledOnce()
})

it('has the key and the microphone once it is on', async () => {
  const { onMicrophone } = show(READY, BYTES)
  screen.getByRole('button', { name: 'Right Ctrl' })
  await userEvent.selectOptions(screen.getByLabelText('Microphone'), 'Headset')
  expect(onMicrophone).toHaveBeenCalledExactlyOnceWith('Headset')
})

it('shows the files that come while it can be used, and why they did not', async () => {
  show(READY, 168_000_000)
  screen.getByText('168 of 672 MB')
  screen.getByRole('button', { name: 'Right Ctrl' })
  cleanup()
  const { onTurnOn } = show(READY, 168_000_000, {}, 'There is no connection.')
  screen.getByText('There is no connection.')
  expect(screen.queryByText('168 of 672 MB')).toBeNull()
  await press('Try again')
  expect(onTurnOn).toHaveBeenCalledOnce()
})

it('says why a change was refused', () => {
  show(READY, BYTES, { problem: 'The host is away.' })
  expect(screen.getByRole('alert').textContent).toBe('The host is away.')
})

it('keeps a chosen microphone that is gone in sight', async () => {
  const { onMicrophone } = show({ kind: 'ready' }, BYTES, { microphone: 'Old one' })
  const select = screen.getByLabelText<HTMLSelectElement>('Microphone')
  expect(select.selectedOptions[0]?.textContent).toBe('Old one, not connected')
  await userEvent.selectOptions(select, 'System default')
  expect(onMicrophone).toHaveBeenCalledExactlyOnceWith(null)
})

it('keeps custom words and what each sounds like, and a meaning unseen', async () => {
  const { onWords } = show(READY, BYTES)
  const list = screen.getByRole('list', { name: 'Custom words' })
  expect(within(list).getAllByRole('listitem').map((row) => [...row.querySelectorAll('span')].map((each) => each.textContent))).toEqual([
    ['Floti', 'floaty, flow tea'],
    ['shop-api', '']
  ])
  expect(screen.queryByLabelText('Meaning')).toBeNull()
  await userEvent.type(screen.getByLabelText('Word'), ' Trackr ')
  await userEvent.type(screen.getByLabelText('Sounds like'), 'tracker, , track her,tracker')
  await userEvent.click(screen.getByRole('button', { name: 'Add' }))
  expect(onWords).toHaveBeenLastCalledWith([...WORDS, { word: 'Trackr', heard: ['tracker', 'track her'], what: null }])
  expect(screen.getByLabelText<HTMLInputElement>('Word').value).toBe('')
  // Added again it takes the place of the last, by Enter as well.
  await userEvent.type(screen.getByLabelText('Word'), 'Floti{Enter}')
  expect(onWords).toHaveBeenLastCalledWith([WORDS[1], { word: 'Floti', heard: [], what: 'This app' }])
  await userEvent.click(screen.getByRole('button', { name: 'Remove shop-api' }))
  expect(onWords).toHaveBeenLastCalledWith([WORDS[0]])
})

it('says so where this computer cannot run it', () => {
  show({ kind: 'unavailable' })
  screen.getByText('Speech dictation does not run on this PC.')
  expect(screen.queryByRole('switch')).toBeNull()
})
