import type { ListedModels } from '@floti/core/types'
import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { useState } from 'react'
import { describe, expect, it, vi } from 'vitest'
import { ModelPicker } from './ModelPicker'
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
      ['anthropic', ['opus', 'haiku']],
      ['openai', ['gpt-mini']],
      ['ollama', ['qwen2.5-coder:7b']]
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

  it('does not open while it is disabled', async () => {
    render(<ModelPicker label="Model" program={SHORT} value={null} onChange={vi.fn()} disabled invalid />)
    expect(field().getAttribute('aria-invalid')).toBe('true')
    await userEvent.click(field())
    expect(screen.queryByRole('listbox')).toBeNull()
  })
})
