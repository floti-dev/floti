import type { ListedModels } from '@floti/core/types'
import { act, fireEvent, render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { useState } from 'react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { LocalModelsContext, type PickerLocalModels } from './LocalModelsContext'
import { ModelPicker, ModelsPicker } from './ModelPicker'
import { ModelProvidersContext, type PickerProviders } from './ModelProvidersContext'
import { LOCAL_STATE, localModel } from './settings/localModels.testkit'
import { Overlay } from './Overlay'

const SHORT: ListedModels = { models: ['opus', 'sonnet'] }
const LONG: ListedModels = {
  models: ['anthropic/opus', 'anthropic/haiku', 'openai/gpt-mini', 'openai/gpt', 'ollama/qwen2.5-coder:7b'],
  favoriteModels: ['openai/gpt']
}

function show(program: ListedModels | null, initial: string | null = null): ReturnType<typeof vi.fn> {
  const onChange = vi.fn()
  function Holder(): React.JSX.Element {
    const [value, setValue] = useState(initial)
    return (
      <ModelPicker
        label="Model"
        program={program}
        value={value}
        onChange={(model) => {
          setValue(model)
          onChange(model)
        }}
      />
    )
  }
  render(<Holder />)
  return onChange
}

const field = (): HTMLElement => screen.getByRole('combobox', { name: 'Model' })
const search = (): HTMLElement | null => screen.queryByRole('combobox', { name: 'Search or type a model' })
const options = (): string[] => screen.getAllByRole('option').map((option) => option.textContent ?? '')
/** The row the keys are on. */
const active = (): string | null => {
  const at = (search() ?? screen.getByRole('listbox')).getAttribute('aria-activedescendant')
  return at === null ? null : (document.getElementById(at)?.textContent ?? null)
}

afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

describe('ModelPicker', () => {
  it('shows a short list plain, with no search and no groups, and chooses from it', async () => {
    const onChange = show(SHORT)
    expect(field().textContent).toBe('Default')
    await userEvent.click(field())
    expect(options()).toEqual(['Default', 'opus', 'sonnet', 'Other…'])
    expect(search()).toBeNull()
    expect(screen.queryByRole('group')).toBeNull()
    expect(screen.queryByRole('separator')).toBeNull()
    await userEvent.click(screen.getByRole('option', { name: 'sonnet' }))
    expect(onChange).toHaveBeenCalledWith('sonnet')
    expect(screen.queryByRole('listbox')).toBeNull()
    expect(field().textContent).toBe('sonnet')
    expect(document.activeElement).toBe(field())
  })

  it('groups a longer list, the favorites first with their provider', async () => {
    show(LONG, 'anthropic/haiku')
    expect(field().textContent).toBe('haiku')
    await userEvent.click(field())
    const groups = screen.getAllByRole('group').map((group) => [
      group.getAttribute('aria-label'),
      within(group).getAllByRole('option').map((option) => option.textContent)
    ])
    expect(groups).toEqual([
      ['Favorites', ['gptopenai']],
      ['anthropic', ['anthropic2, open', 'opus', 'haiku']],
      ['openai', ['openai1, open', 'gpt-mini']],
      ['ollama', ['ollama1, open', 'qwen2.5-coder:7b']]
    ])
    expect(screen.getByRole('option', { selected: true }).textContent).toBe('haiku')
    expect(active()).toBe('haiku')
    expect(document.activeElement).toBe(search())
  })

  it('is used by keyboard alone: opened, searched, walked and chosen', async () => {
    const onChange = show(LONG)
    await userEvent.tab()
    await userEvent.keyboard('{ArrowDown}')
    expect(active()).toBe('Default')
    await userEvent.keyboard('{ArrowUp}')
    expect(active()).toBe('qwen2.5-coder:7b')
    await userEvent.keyboard('gpt')
    expect(options()).toEqual(['gptopenai', 'gpt-mini', 'Use gpt'])
    expect(active()).toBe('gptopenai')
    await userEvent.keyboard('{ArrowDown}{Enter}')
    expect(onChange).toHaveBeenLastCalledWith('openai/gpt-mini')
    expect(document.activeElement).toBe(field())
    // A letter on the closed field starts the search with it.
    await userEvent.keyboard('opus{Enter}')
    expect(onChange).toHaveBeenLastCalledWith('anthropic/opus')
  })

  it('takes a model the program does not list as it is typed, and offers it while it is chosen', async () => {
    const onChange = show(LONG)
    await userEvent.click(field())
    await userEvent.keyboard('ollama/llama3.2:3b{Enter}')
    expect(onChange).toHaveBeenCalledWith('ollama/llama3.2:3b')
    expect(field().textContent).toBe('ollama/llama3.2:3b')
    await userEvent.click(field())
    expect(options().slice(0, 2)).toEqual(['Default', 'ollama/llama3.2:3b'])
    expect(active()).toBe('ollama/llama3.2:3b')
  })

  it('has a search behind Other in a short list, and with no list at all', async () => {
    const onChange = show(SHORT)
    await userEvent.click(field())
    await userEvent.click(screen.getByRole('option', { name: 'Other…' }))
    expect(document.activeElement).toBe(search())
    expect(options()).toEqual(['Default', 'opus', 'sonnet'])
    await userEvent.keyboard('my-model{Enter}')
    expect(onChange).toHaveBeenCalledWith('my-model')
  })

  it('offers Default and Other where nothing is known of the models', async () => {
    show(null)
    await userEvent.click(field())
    expect(options()).toEqual(['Default', 'Other…'])
  })

  it('goes back to Default, and says nothing where the choice is the same', async () => {
    const onChange = show(SHORT, 'opus')
    await userEvent.click(field())
    await userEvent.keyboard('{Enter}')
    expect(onChange).not.toHaveBeenCalled()
    await userEvent.click(field())
    await userEvent.click(screen.getByRole('option', { name: 'Default' }))
    expect(onChange).toHaveBeenCalledWith(null)
  })

  it('closes on Escape without closing or starting the dialog it is in', async () => {
    const onDismiss = vi.fn()
    const onKeyDown = vi.fn()
    render(
      <Overlay aria-label="Dialog" onDismiss={onDismiss} onKeyDown={onKeyDown}>
        <ModelPicker label="Model" program={LONG} value={null} onChange={vi.fn()} />
      </Overlay>
    )
    await userEvent.click(field())
    await userEvent.keyboard('gpt{Escape}')
    expect(screen.queryByRole('listbox')).toBeNull()
    expect(onDismiss).not.toHaveBeenCalled()
    expect(onKeyDown).not.toHaveBeenCalled()
    expect(document.activeElement).toBe(field())
  })

  it('keeps the keyboard in the search for a press on the glass, the padding or a group’s name', async () => {
    const onDismiss = vi.fn()
    render(
      <Overlay aria-label="Dialog" onDismiss={onDismiss}>
        <ModelPicker label="Model" program={LONG} value={null} onChange={vi.fn()} />
      </Overlay>
    )
    await userEvent.click(field())
    const popup = document.querySelector<HTMLElement>('[data-model-popup]')!
    for (const pressed of [popup, popup.querySelector('svg')!, screen.getByText('Favorites')]) {
      await userEvent.click(pressed)
      expect(document.activeElement).toBe(search())
    }
    await userEvent.keyboard('qwen')
    expect(options()).toEqual(['qwen2.5-coder:7b', 'Use qwen'])
    await userEvent.click(popup)
    await userEvent.keyboard('{Escape}')
    expect(screen.queryByRole('listbox')).toBeNull()
    expect(onDismiss).not.toHaveBeenCalled()
  })

  it('stays open, with what was typed, while another window has the keyboard', async () => {
    show(LONG)
    await userEvent.click(field())
    await userEvent.keyboard('qwen')
    const focused = vi.spyOn(document, 'hasFocus').mockReturnValue(false)
    fireEvent.blur(window)
    focused.mockReturnValue(true)
    fireEvent.focus(window)
    expect(document.activeElement).toBe(search())
    expect((search() as HTMLInputElement).value).toBe('qwen')
  })

  it('closes when the window changes size, and the field has the keyboard', async () => {
    show(LONG)
    await userEvent.click(field())
    vi.stubGlobal('innerHeight', window.innerHeight - 100)
    fireEvent(window, new Event('resize'))
    expect(screen.queryByRole('listbox')).toBeNull()
    expect(document.activeElement).toBe(field())
  })

  it('leaves the keyboard with what a press elsewhere put it on', async () => {
    show(LONG)
    render(<button type="button">Elsewhere</button>)
    await userEvent.click(field())
    await userEvent.click(screen.getByRole('button', { name: 'Elsewhere' }))
    expect(screen.queryByRole('listbox')).toBeNull()
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Elsewhere' }))
  })

  it('stays on the side of the field it opened on, however little is found', async () => {
    let height = 380
    let resized = (): void => undefined
    vi.stubGlobal('innerHeight', 768)
    vi.stubGlobal(
      'ResizeObserver',
      class {
        constructor(callback: () => void) {
          resized = callback
        }
        observe(): void {}
        disconnect(): void {}
      }
    )
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
      return this.hasAttribute('data-model-popup') ? new DOMRect(0, 0, 320, height) : new DOMRect(100, 600, 170, 30)
    })
    show(LONG)
    await userEvent.click(field())
    const { style } = document.querySelector<HTMLElement>('[data-model-popup]')!
    // Over the field, hanging from its top edge.
    expect([style.top, style.bottom, style.maxHeight]).toEqual(['', '172px', '380px'])
    await userEvent.keyboard('qwen')
    height = 100
    act(() => resized())
    expect([style.top, style.bottom, style.height]).toEqual(['', '172px', ''])
  })

  it('does not open while it is disabled', async () => {
    render(<ModelPicker label="Model" program={SHORT} value={null} onChange={vi.fn()} disabled invalid />)
    expect(field().getAttribute('aria-invalid')).toBe('true')
    await userEvent.click(field())
    expect(screen.queryByRole('listbox')).toBeNull()
  })
})

describe('ModelPicker with local models', () => {
  const PI: ListedModels = { models: ['opus'], localModels: true }
  const ready = { ...LOCAL_STATE, models: [localModel('finch', 'Finch Code 8B')] }
  const missing = { ...ready, program: { ...ready.program, standing: { kind: 'missing' as const } } }

  function showLocal(local: PickerLocalModels | null, program = PI): ReturnType<typeof vi.fn> {
    const onChange = vi.fn()
    render(
      <LocalModelsContext.Provider value={local}>
        <ModelPicker label="Model" program={program} value={null} onChange={onChange} />
      </LocalModelsContext.Provider>
    )
    return onChange
  }

  it('lists them with their fit under Local, and chooses one by keyboard', async () => {
    const onSetUp = vi.fn()
    const onChange = showLocal({ state: ready, onOpen: vi.fn(), onSetUp })
    field().focus()
    await userEvent.keyboard('{ArrowDown}')
    const group = within(screen.getByRole('group', { name: 'Local' }))
    expect(group.getAllByRole('option').map((option) => option.textContent)).toEqual(['Local1, open', 'Finch Code 8BFits your card'])
    await userEvent.keyboard('finch{Enter}')
    expect(onChange).toHaveBeenCalledWith('local/finch')
    expect(onSetUp).not.toHaveBeenCalled()
  })

  it('leads to their page instead of choosing while llama.cpp is not there', async () => {
    const onSetUp = vi.fn()
    const onChange = showLocal({ state: missing, onOpen: vi.fn(), onSetUp })
    await userEvent.click(field())
    await userEvent.click(screen.getByRole('option', { name: /Finch/ }))
    expect(onSetUp).toHaveBeenCalledOnce()
    expect(onChange).not.toHaveBeenCalled()
  })

  it('has the host look again as it opens, and takes a server’s model without llama.cpp', async () => {
    const [onSetUp, onOpen] = [vi.fn(), vi.fn()]
    const writer = localModel('ollama/writer:latest', 'writer', { fit: 'unknown', server: 'Ollama' })
    const onChange = showLocal({ state: { ...missing, models: [writer] }, onOpen, onSetUp })
    expect(onOpen).not.toHaveBeenCalled()
    await userEvent.click(field())
    expect(onOpen).toHaveBeenCalledOnce()
    const option = screen.getByRole('option', { name: /writer/ })
    expect(option.textContent).toBe('writerOllama')
    await userEvent.click(option)
    expect(onChange).toHaveBeenCalledWith('local/ollama/writer:latest')
    expect(onSetUp).not.toHaveBeenCalled()
  })

  it('says it is looking before the first look is done', async () => {
    showLocal({ state: { ...ready, models: [], looking: true }, onOpen: vi.fn(), onSetUp: null })
    await userEvent.click(field())
    expect(screen.getByRole('listbox').textContent).toContain('Looking…')
  })

  it('has no Local section where the host says nothing of them, or the program takes none', async () => {
    showLocal({ state: ready, onOpen: vi.fn(), onSetUp: null }, SHORT)
    await userEvent.click(field())
    expect(screen.queryByRole('group', { name: 'Local' })).toBeNull()
  })
})

describe('ModelPicker for a program a provider is connected in', () => {
  const OPENCODE: ListedModels = { id: 'opencode', models: ['opencode/demo'], connectsProviders: true }

  function showWith(providers: PickerProviders | null, program = OPENCODE): ReturnType<typeof vi.fn> {
    const onChange = vi.fn()
    render(
      <ModelProvidersContext.Provider value={providers}>
        <ModelPicker label="Model" program={program} value={null} onChange={onChange} />
      </ModelProvidersContext.Provider>
    )
    return onChange
  }

  it('asks its host again as it opens, and ends with the way to connect one', async () => {
    const providers = { onOpen: vi.fn(), onConnect: vi.fn() }
    const onChange = showWith(providers)
    expect(providers.onOpen).not.toHaveBeenCalled()
    await userEvent.click(field())
    expect(providers.onOpen).toHaveBeenCalledOnce()
    expect(options()).toEqual(['Default', 'opencode/demo', 'Other…', 'Connect a provider'])
    await userEvent.click(screen.getByRole('option', { name: 'Connect a provider' }))
    expect(providers.onConnect).toHaveBeenCalledExactlyOnceWith('opencode')
    expect(screen.queryByRole('listbox')).toBeNull()
    expect(onChange).not.toHaveBeenCalled()
  })

  it('offers it by keyboard where nothing is listed, and in a long list after what was typed', async () => {
    const onConnect = vi.fn()
    showWith({ onOpen: vi.fn(), onConnect }, { ...OPENCODE, models: [] })
    field().focus()
    await userEvent.keyboard('{ArrowDown}')
    expect(options()).toEqual(['Default', 'Other…', 'Connect a provider'])
    await userEvent.keyboard('{ArrowUp}{Enter}')
    expect(onConnect).toHaveBeenCalledExactlyOnceWith('opencode')
  })

  it('keeps it last in a searched list', async () => {
    const many = Array.from({ length: 400 }, (_, at) => `openrouter/model-${String(at)}`)
    showWith({ onOpen: vi.fn(), onConnect: vi.fn() }, { ...OPENCODE, models: many })
    await userEvent.click(field())
    await userEvent.keyboard('model-399')
    expect(options()).toEqual(['model-399', 'Use model-399', 'Connect a provider'])
  })

  it('offers none where leaving would lose what is being edited', async () => {
    showWith({ onOpen: vi.fn(), onConnect: null })
    await userEvent.click(field())
    expect(screen.queryByRole('option', { name: 'Connect a provider' })).toBeNull()
  })

  it('offers none for another program', async () => {
    showWith({ onOpen: vi.fn(), onConnect: vi.fn() }, { id: 'codex', models: ['gpt-demo'] })
    await userEvent.click(field())
    expect(options()).toEqual(['Default', 'gpt-demo', 'Other…'])
  })
})

describe('ModelPicker with several providers', () => {
  const many = (count: number, provider: string): string[] => Array.from({ length: count }, (_, at) => `${provider}/model-${String(at)}`)
  const FOUR: ListedModels = { models: [...many(9, 'alpha'), ...many(2, 'beta'), ...many(380, 'router'), ...many(12, 'gamma')] }
  const headers = (): string[] => options().filter((text) => /, (open|closed)$/.test(text))

  it('folds them by provider, opening the short one and the chosen model’s', async () => {
    show(FOUR, 'gamma/model-1')
    await userEvent.click(field())
    expect(headers()).toEqual(['alpha9, closed', 'beta2, open', 'router380, closed', 'gamma12, open'])
    expect(options()).toHaveLength(1 + 4 + 2 + 12)
    await userEvent.click(screen.getByRole('option', { name: /^alpha/ }))
    expect(options()).toHaveLength(1 + 4 + 2 + 12 + 9)
  })

  it('opens with Enter and Right, closes with Left, and goes from a model to its provider', async () => {
    const onChange = show(FOUR)
    await userEvent.click(field())
    await userEvent.keyboard('{ArrowDown}')
    expect(active()).toBe('alpha9, closed')
    await userEvent.keyboard('{Enter}')
    expect(active()).toBe('alpha9, open')
    await userEvent.keyboard('{ArrowLeft}')
    expect(active()).toBe('alpha9, closed')
    await userEvent.keyboard('{ArrowRight}{ArrowDown}{ArrowDown}')
    expect(active()).toBe('model-1')
    await userEvent.keyboard('{ArrowLeft}')
    expect(active()).toBe('alpha9, open')
    expect(onChange).not.toHaveBeenCalled()
  })

  it('finds a model of a closed provider, and is as it was once the search is cleared', async () => {
    const onChange = show(FOUR)
    await userEvent.click(field())
    await userEvent.click(screen.getByRole('option', { name: /^alpha/ }))
    await userEvent.keyboard('model-379')
    expect(options()).toEqual(['model-379', 'Use model-379'])
    await userEvent.clear(search()!)
    expect(headers()).toEqual(['alpha9, open', 'beta2, open', 'router380, closed', 'gamma12, closed'])
    await userEvent.keyboard('model-379{Enter}')
    expect(onChange).toHaveBeenCalledExactlyOnceWith('router/model-379')
  })

  it('keeps the way to connect a provider below them all, with nothing found too', async () => {
    render(
      <ModelProvidersContext.Provider value={{ onOpen: vi.fn(), onConnect: vi.fn() }}>
        <ModelPicker label="Model" program={{ ...FOUR, id: 'opencode', connectsProviders: true }} value={null} onChange={vi.fn()} />
      </ModelProvidersContext.Provider>
    )
    await userEvent.click(field())
    expect(options().at(-1)).toBe('Connect a provider')
    await userEvent.keyboard('nothing like it')
    expect(options()).toEqual(['Use nothing like it', 'Connect a provider'])
  })

  it('folds in the several-models picker too, open where a chosen model is', async () => {
    render(<ModelsPicker label="Model" program={FOUR} value={['alpha/model-3']} onChange={vi.fn()} />)
    await userEvent.click(field())
    expect(headers()).toEqual(['alpha9, open', 'beta2, open', 'router380, closed', 'gamma12, closed'])
  })
})
