import { cleanup, render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import type { LocalModelsState } from '@floti/core/types'
import { SettingsPane } from '../SettingsPane'
import { localModel, localModels, LOCAL_STATE } from './localModels.testkit'
import type { LocalModelsData } from './localModelsData'
import { BUILDBOX, BUILDBOX_AWAY, settingsData } from './settings.testkit'
import type { SettingsPaneProps } from './data'

/** Settings > Programs > Local models: each state it has a way to say, and what each control asks of the host. */

function page(patch: Partial<LocalModelsData> = {}, data: Partial<SettingsPaneProps> = {}) {
  const models = localModels(patch)
  render(<SettingsPane {...settingsData({ section: 'local-models', localModels: models, ...data })} />)
  return models
}

const state = (patch: Partial<LocalModelsState>): LocalModelsState => ({ ...LOCAL_STATE, ...patch })
const program = (patch: Partial<LocalModelsState['program']>): LocalModelsState =>
  state({ program: { ...LOCAL_STATE.program, ...patch } })
const computer = (patch: Partial<LocalModelsState['computer']>): LocalModelsState =>
  state({ computer: { ...LOCAL_STATE.computer, ...patch } })

const row = (id: string): HTMLElement => document.querySelector<HTMLElement>(`[data-local-model="${id}"]`)!
const button = (name: string): HTMLElement => screen.getByRole('button', { name })

describe('before llama.cpp is there', () => {
  it('offers the download and says where it goes, with the models that were found', async () => {
    const models = page({ state: program({ standing: { kind: 'missing' }, here: 0 }) })
    expect(models.onLook).toHaveBeenCalledTimes(1)
    expect(document.body.textContent).toContain('700 MB')
    expect(document.body.textContent).toContain('C:\\floti\\llama')
    expect(row('oriole').textContent).toContain('55 GB')
    expect(row('oriole').textContent).toContain('Too big')
    // Nothing is set of a model, or of the computer, before there is something to run it.
    expect(screen.queryByRole('button', { name: /^Options/ })).toBeNull()
    expect(screen.queryByRole('button', { name: 'Change graphics card' })).toBeNull()
    await userEvent.click(button('Download'))
    expect(models.onDownload).toHaveBeenCalled()
  })

  it('shows how far a download is and stops it', async () => {
    const models = page({ state: program({ standing: { kind: 'downloading' }, here: 350_000_000 }) })
    expect(screen.getByRole('progressbar').getAttribute('aria-valuenow')).toBe('350000000')
    expect(document.body.textContent).toContain('350 of 700 MB')
    await userEvent.click(button('Stop'))
    expect(models.onStopDownload).toHaveBeenCalled()
  })

  it('says why a download failed and tries again', async () => {
    const models = page({ state: program({ standing: { kind: 'failed', why: 'The disk is full.' }, here: 1 }) })
    expect(screen.getByRole('alert').textContent).toBe('The disk is full.')
    await userEvent.click(button('Try again'))
    expect(models.onDownload).toHaveBeenCalled()
  })

  it('offers nothing where there is no download for the computer', () => {
    page({ state: program({ standing: { kind: 'unavailable' }, bytes: 0, here: 0 }) })
    expect(document.body.textContent).toContain('No download for this computer.')
    expect(screen.queryByRole('button', { name: /Download|Try again|Change download/ })).toBeNull()
    expect(button('Locate')).toBeTruthy()
  })

  it('takes another folder for the download, by the picker here and typed for another computer', async () => {
    const here = page({ state: program({ standing: { kind: 'missing' } }) })
    await userEvent.click(button('Change download folder'))
    expect(here.onChange).toHaveBeenCalledWith({ localModelProgramFolder: 'C:\\more models' })
  })
})

describe('a llama.cpp the user already has', () => {
  const missing = program({ standing: { kind: 'missing' }, here: 0 })
  const located = program({ own: true, located: true, folder: 'C:\\tools\\llama', version: '1.2.0' })
  const refusal = 'There is no llama-server in that folder.'

  it.each([
    ['missing', missing],
    ['failed', program({ standing: { kind: 'failed', why: 'The disk is full.' } })]
  ])('is located by the picker while the download is %s, and says in place why it was refused', async (_name, shown) => {
    const models = page({ state: shown, onLocate: vi.fn(async () => refusal) })
    await userEvent.click(button('Locate'))
    expect(models.onLocate).toHaveBeenCalledWith('C:\\more models')
    expect((await screen.findByText(refusal)).getAttribute('role')).toBe('alert')
  })

  it('is not offered while the download runs', () => {
    page({ state: program({ standing: { kind: 'downloading' } }) })
    expect(screen.queryByRole('button', { name: 'Locate' })).toBeNull()
  })

  it('is typed for another computer', async () => {
    const models = page({ state: missing, onChooseFolder: undefined, onLocate: vi.fn(async () => refusal) }, { host: BUILDBOX })
    await userEvent.click(button('Locate'))
    await userEvent.type(screen.getByRole('textbox', { name: 'llama.cpp location' }), '/opt/llama{Enter}')
    expect(models.onLocate).toHaveBeenCalledWith('/opt/llama')
    expect((await screen.findByRole('alert')).textContent).toBe(refusal)
  })

  it('shows its version and folder, and is forgotten by Stop using', async () => {
    const models = page({ state: located })
    const place = document.querySelector<HTMLElement>('[data-local-program-place]')!
    expect([place.textContent, place.title]).toEqual(['C:\\tools\\llama', 'C:\\tools\\llama'])
    expect(document.body.textContent).toContain('1.2.0')
    expect(screen.queryByRole('button', { name: /Locate|Remove llama/ })).toBeNull()
    await userEvent.click(button('Stop using'))
    expect(models.onChange).toHaveBeenCalledWith({ localModelProgram: null })
  })

  it('can stand in for a downloaded one', async () => {
    const models = page()
    await userEvent.click(button('Locate'))
    expect(models.onLocate).toHaveBeenCalledWith('C:\\more models')
  })

  it('is said to be gone where nothing else is there, with Locate and Download', () => {
    page({ state: program({ standing: { kind: 'missing' }, lost: true }) })
    expect(document.body.textContent).toContain('llama.cpp is no longer at that place.')
    expect(button('Locate')).toBeTruthy()
    expect(button('Download')).toBeTruthy()
  })
})

describe('with llama.cpp there', () => {
  it('shows the computer, chooses the card by keyboard and limits the memory', async () => {
    const models = page()
    expect(document.querySelector('[data-local-card]')!.textContent).toBe('Example Card')
    expect(document.querySelector('[data-local-memory]')!.textContent).toBe('32 GB')
    button('Change graphics card').focus()
    await userEvent.keyboard('{Enter}')
    expect(screen.getAllByRole('option').map((each) => each.textContent)).toEqual(['Automatic', 'Example Card16 GB', 'Processor only'])
    await userEvent.keyboard('{End}{Enter}')
    expect(models.onChange).toHaveBeenCalledWith({ localModelCard: 'none' })
    await userEvent.click(button('Change memory limit'))
    await userEvent.keyboard('24{Enter}')
    expect(models.onChange).toHaveBeenCalledWith({ localModelMemoryLimit: 24 * 1024 ** 3 })
  })

  it.each([
    ['cards that could not be looked for', computer({ cards: [], card: null, cardKnown: false }), 'Couldn’t check'],
    ['no card', computer({ cards: [], card: null }), 'None found'],
    ['the processor alone', computer({ card: null }), 'Processor only']
  ])('says of %s', (_name, shown, said) => {
    page({ state: shown })
    expect(document.querySelector('[data-local-card]')!.textContent).toBe(said)
  })

  it('unloads the loaded model, says a fit it does not know, and why one did not load', async () => {
    const models = page({
      state: state({
        models: [
          ...LOCAL_STATE.models,
          localModel('grove', 'Grove 32B', { fit: 'unknown', standing: 'loading', progress: 40 }),
          localModel('aster', 'Aster 14B', { problem: 'It did not fit.' })
        ]
      })
    })
    expect(row('grove').textContent).toContain('Fit unknown')
    expect(row('grove').textContent).toContain('Loading 40%')
    expect(row('aster').textContent).toContain('It did not fit.')
    expect(within(row('oriole')).queryByRole('button', { name: /Unload/ })).toBeNull()
    await userEvent.click(button('Unload Finch Code 8B'))
    expect(models.onUnload).toHaveBeenCalledWith('finch')
  })

  it('removes the llama.cpp it downloaded, and not the user’s own', async () => {
    const models = page()
    await userEvent.click(button('Remove llama.cpp'))
    expect(models.onRemoveProgram).toHaveBeenCalled()
  })

  it('has no Remove for the user’s own llama.cpp', () => {
    page({ state: program({ own: true }) })
    expect(screen.queryByRole('button', { name: 'Remove llama.cpp' })).toBeNull()
  })
})

describe('the preset file', () => {
  const file = { path: 'D:\\llama\\models.ini', own: true, problem: null }

  it('is chosen by the picker, and typed for another computer', async () => {
    const here = page()
    await userEvent.click(button('Choose preset file'))
    expect(here.onChange).toHaveBeenCalledWith({ localModelPreset: 'C:\\llama\\models.ini' })
    cleanup()
    const there = page({ onChooseFile: undefined, onChange: vi.fn(async () => 'expected an absolute path') }, { host: BUILDBOX })
    await userEvent.click(button('Choose preset file'))
    await userEvent.type(screen.getByRole('textbox', { name: 'Preset file' }), 'models.ini{Enter}')
    expect(there.onChange).toHaveBeenCalledWith({ localModelPreset: 'models.ini' })
    expect((await screen.findByRole('alert')).textContent).toBe('expected an absolute path')
  })

  it('shows its path, and is let go of by Stop using', async () => {
    const models = page({ state: state({ preset: file }) })
    const path = document.querySelector<HTMLElement>('[data-local-preset]')!
    expect([path.textContent, path.title]).toEqual([file.path, file.path])
    expect(screen.queryByRole('button', { name: 'Choose preset file' })).toBeNull()
    await userEvent.click(button('Stop using the preset file'))
    expect(models.onChange).toHaveBeenCalledWith({ localModelPreset: null })
  })

  it('says where it is broken', () => {
    page({ state: state({ preset: { ...file, problem: 'Line 4: the section has no name.' } }) })
    expect(document.querySelector('[data-local-preset-problem]')!.textContent).toBe('Line 4: the section has no name.')
  })

  it('has Choose beside one the environment names, and no row for a host that takes none', () => {
    page({ state: state({ preset: { ...file, own: false } }) })
    expect(document.querySelector('[data-local-preset]')!.textContent).toBe(file.path)
    expect(button('Choose preset file')).toBeTruthy()
    cleanup()
    const { preset: _, ...older } = state({})
    page({ state: older })
    expect(screen.queryByRole('button', { name: 'Choose preset file' })).toBeNull()
  })
})

describe('folders', () => {
  it('counts what a folder holds, says one cannot be read, adds one and removes the user’s', async () => {
    const models = page()
    const folders = screen.getByRole('list', { name: 'Model folders' })
    const [shared, gone] = within(folders).getAllByRole('listitem')
    expect(shared!.textContent).toContain('2 models')
    expect(gone!.textContent).toContain('Can’t be read')
    await userEvent.click(button('Add folder'))
    expect(models.onChange).toHaveBeenCalledWith({ localModelFolders: ['D:\\gone', 'C:\\more models'] })
    await userEvent.click(button('Remove gone'))
    expect(models.onChange).toHaveBeenCalledWith({ localModelFolders: [] })
  })

  it('takes a typed folder for another computer and says why it was refused', async () => {
    const models = page({ onChooseFolder: undefined, onChange: vi.fn(async () => 'expected an absolute path') }, { host: BUILDBOX })
    expect(screen.queryByRole('button', { name: 'Add folder' })).toBeNull()
    await userEvent.type(screen.getByRole('textbox', { name: 'Model folder on buildbox' }), 'models{Enter}')
    expect(models.onChange).toHaveBeenCalledWith({ localModelFolders: ['D:\\gone', 'models'] })
    expect((await screen.findByRole('alert')).textContent).toBe('expected an absolute path')
  })

  it('says there are no models and no folders', () => {
    page({ state: state({ models: [], folders: [] }) })
    expect(document.body.textContent).toContain('No models found. Add a folder that has GGUF files.')
    expect(document.body.textContent).toContain('No model folders.')
  })

  it('shows nothing as final while the first look is made', () => {
    page({ state: { ...program({ standing: { kind: 'unavailable' } }), models: [], folders: [], servers: [], looking: true } })
    expect(screen.getByRole('status').textContent).toBe('Looking…')
    expect(document.body.textContent).not.toContain('No download')
    expect(document.body.textContent).not.toContain('No models')
  })
})

describe('servers', () => {
  const servers = (): HTMLElement[] => within(screen.getByRole('list', { name: 'Servers' })).getAllByRole('listitem')

  it('says each one’s name, address and models, or why it has none, and removes only the user’s', async () => {
    const models = page()
    const [ollama, added] = servers()
    expect(ollama!.textContent).toBe('Ollamahttp://127.0.0.1:114341 model')
    expect(within(ollama!).queryByRole('button')).toBeNull()
    // Its name is its address, which stands there once.
    expect(added!.textContent).toBe('10.0.0.4:8000Doesn’t answerRemove')
    await userEvent.click(button('Remove 10.0.0.4:8000'))
    expect(models.onChange).toHaveBeenCalledWith({ localModelServers: [] })
  })

  it('says one wants a key', () => {
    page({
      state: state({
        servers: [
          { name: 'LM Studio', address: 'http://10.0.0.4:1234', own: true, models: 0, standing: 'wantsKey' },
          { name: 'box', address: 'http://box', own: true, models: 0, standing: 'looking' }
        ]
      })
    })
    // One that has not answered yet can be removed as any other.
    expect(screen.getByText('Looking…')).toBeTruthy()
    expect(screen.getByRole('button', { name: 'Remove box' })).toBeTruthy()
    expect(servers()[0]!.textContent).toContain('Wants a key')
  })

  it('adds a typed address, says why one was refused, and adds none twice', async () => {
    const onChange = vi.fn<(patch: object) => Promise<string | null>>(async () => 'expected an address')
    page({ onChange })
    await userEvent.click(button('Add server'))
    const field = screen.getByRole('textbox', { name: 'Server address' })
    await userEvent.type(field, 'not an address{Enter}')
    expect((await screen.findByRole('alert')).textContent).toBe('Type an address, such as http://localhost:8000.')
    expect(onChange).not.toHaveBeenCalled()
    await userEvent.clear(field)
    await userEvent.type(field, 'localhost:9000{Enter}')
    expect(onChange).toHaveBeenCalledWith({ localModelServers: ['http://10.0.0.4:8000', 'http://localhost:9000'] })
    expect((await screen.findByRole('alert')).textContent).toBe('expected an address')
    await userEvent.clear(field)
    await userEvent.type(field, 'http://10.0.0.4:8000/{Enter}')
    expect(onChange).toHaveBeenCalledOnce()
    expect(screen.queryByRole('textbox', { name: 'Server address' })).toBeNull()
  })

  it('is a heading and Add server where there is none, and nothing for a host that knows none', () => {
    page({ state: state({ servers: [] }) })
    expect(screen.queryByRole('list', { name: 'Servers' })).toBeNull()
    expect(button('Add server')).toBeTruthy()
    cleanup()
    const { servers: _, ...older } = state({})
    page({ state: older })
    expect(screen.queryByRole('button', { name: 'Add server' })).toBeNull()
  })

  it('keeps their models out of the list of files', () => {
    const { models } = state({})
    page({ state: state({ models: [...models, localModel('ollama/writer', 'writer', { server: 'Ollama' })] }) })
    expect(row('oriole')).toBeTruthy()
    expect(row('ollama/writer')).toBeNull()
  })
})

describe('the options of a model', () => {
  const open = async (patch: Partial<LocalModelsData> = {}) => {
    const models = page(patch)
    await userEvent.click(button('Options for Finch Code 8B'))
    return models
  }
  const automatic = { contextSize: null, cardLimit: null, memoryLimit: null, keepLoadedMinutes: null, extra: null }

  it('is left with the keyboard back on the button that opened it', async () => {
    const models = await open()
    expect(screen.getByRole('heading', { level: 2 }).textContent).toBe('Finch Code 8B')
    expect(button('Reset to defaults')).toHaveProperty('disabled', true)
    expect(document.activeElement).toBe(button('Local models'))
    await userEvent.keyboard('{Enter}')
    expect(document.activeElement).toBe(button('Options for Finch Code 8B'))
    expect(models.onSetOptions).not.toHaveBeenCalled()
  })

  it('sets each option, and leaves the others automatic', async () => {
    const models = await open()
    await userEvent.type(screen.getByRole('textbox', { name: 'Context size' }), '32,768{Enter}')
    expect(models.onSetOptions).toHaveBeenLastCalledWith('finch', { ...automatic, contextSize: 32_768 })
    await userEvent.click(button('Graphics card limit: Automatic'))
    await userEvent.keyboard('8{Enter}')
    expect(models.onSetOptions).toHaveBeenLastCalledWith('finch', { ...automatic, cardLimit: 8 * 1024 ** 3 })
    await userEvent.click(screen.getByRole('switch', { name: 'Keep loaded' }))
    expect(models.onSetOptions).toHaveBeenLastCalledWith('finch', { ...automatic, keepLoadedMinutes: 0 })
    await userEvent.click(button('Increase minutes'))
    expect(models.onSetOptions).toHaveBeenLastCalledWith('finch', { ...automatic, keepLoadedMinutes: 11 })
    await userEvent.type(screen.getByRole('textbox', { name: 'Extra options' }), '--threads 6 --path "a b"{Enter}')
    expect(models.onSetOptions).toHaveBeenLastCalledWith('finch', { ...automatic, extra: ['--threads', '6', '--path', 'a b'] })
  })

  it('shows what the preset file gives where nothing is set', async () => {
    const preset = { ...automatic, contextSize: 16_384, keepLoadedMinutes: 0, extra: ['--temp', '0.7'] }
    const models = await open({ state: state({ models: [localModel('finch', 'Finch Code 8B', { preset })] }) })
    expect(screen.getByRole<HTMLInputElement>('textbox', { name: 'Context size' })).toMatchObject({ value: '', placeholder: '16,384' })
    expect(document.querySelector('[data-local-preset-extra]')!.textContent).toBe('Preset file: --temp 0.7')
    expect(button('Reset to defaults')).toHaveProperty('disabled', true)
    // On is not what the file has, so it is set.
    await userEvent.click(screen.getByRole('switch', { name: 'Keep loaded' }))
    expect(models.onSetOptions).toHaveBeenLastCalledWith('finch', { ...automatic, keepLoadedMinutes: 10 })
  })

  it('shows what was set and resets it', async () => {
    const options = { ...automatic, contextSize: 32_768, keepLoadedMinutes: 0 }
    const models = await open({ state: state({ models: [localModel('finch', 'Finch Code 8B', { options })] }) })
    expect(screen.getByRole<HTMLInputElement>('textbox', { name: 'Context size' }).value).toBe('32,768')
    expect(screen.queryByRole('button', { name: 'Increase minutes' })).toBeNull()
    await userEvent.click(button('Reset to defaults'))
    expect(models.onSetOptions).toHaveBeenCalledWith('finch', null)
  })
})

describe('a computer that says nothing of local models', () => {
  it('has no page and no row for them', () => {
    render(<SettingsPane {...settingsData({ section: 'local-models' })} />)
    expect(document.querySelector('[data-settings-section]')!.getAttribute('data-settings-section')).toBe('programs')
    expect(screen.queryByRole('button', { name: 'Manage local models' })).toBeNull()
  })

  it('is only said to be out of reach while it is', () => {
    page({}, { host: BUILDBOX_AWAY })
    expect(screen.getByRole('status').textContent).toContain('Can’t connect to buildbox.')
    expect(document.querySelector('[data-local-model]')).toBeNull()
  })

  it('is reached from Programs where it does', async () => {
    const data = settingsData({ section: 'programs', localModels: localModels() })
    render(<SettingsPane {...data} />)
    await userEvent.click(button('Manage local models'))
    expect(data.onShowSection).toHaveBeenCalledWith('local-models')
  })
})
