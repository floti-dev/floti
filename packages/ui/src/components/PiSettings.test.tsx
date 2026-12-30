import { render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import type { PiProbed, PiServer, PiServerDraft, PiSetup } from '@floti/core/types'
import { PiPage, type PiPageProps } from './PiSettings'

/** Settings > Programs > Pi: what each control sends the host, and what the page says of a file Pi ignores. */

const LAB: PiServer = {
  id: 'lab',
  name: 'Lab',
  baseUrl: 'http://lab:8000/v1',
  api: 'openai-completions',
  key: { kind: 'set' },
  developerRole: false,
  reasoningEffort: false,
  models: [{ id: 'qwen', contextWindow: 32768, maxTokens: null, reasoning: true }]
}

const preset = { api: 'openai-completions', developerRole: false, reasoningEffort: false }

const SETUP: PiSetup = {
  modelsFile: { path: '/home/me/.pi/agent/models.json', problem: null },
  settingsFile: { path: '/home/me/.pi/agent/settings.json', problem: null },
  servers: [LAB],
  presets: [
    { id: 'ollama', name: 'Ollama', baseUrl: 'http://localhost:11434/v1', ...preset },
    { id: 'other', name: 'Other', baseUrl: '', ...preset }
  ],
  favorites: [],
  tools: [
    { id: 'read', on: true },
    { id: 'grep', on: false }
  ],
  extensions: [{ id: 'mcp', on: true }],
  packages: ['npm:demo']
}

function page(props: Partial<PiPageProps> = {}) {
  const found: PiProbed = { baseUrl: 'http://localhost:11434/v1', models: [{ id: 'new', contextWindow: 8192, maxTokens: null, reasoning: false }] }
  const sent = {
    onRun: vi.fn(),
    onChange: vi.fn(),
    onProbe: vi.fn<PiPageProps['onProbe']>(async () => found),
    onSaveServer: vi.fn<(draft: PiServerDraft) => Promise<string | null>>(async () => null),
    onRemoveServer: vi.fn(),
    onOpenFile: vi.fn()
  }
  render(
    <PiPage
      hostName="This PC"
      setup={SETUP}
      providers={[
        { id: 'anthropic', name: 'Anthropic', signedIn: true, common: true },
        { id: 'openai', name: 'OpenAI', signedIn: null, common: true },
        { id: 'llama.cpp', name: 'llama.cpp', signedIn: false, common: true },
        { id: 'groq', name: 'Groq', signedIn: false, common: false }
      ]}
      models={{ models: ['anthropic/claude-demo'] }}
      problem={null}
      running={null}
      {...sent}
      {...props}
    />
  )
  return sent
}

const group = (name: string): HTMLElement => screen.getByRole('region', { name })

describe('PiPage', () => {
  it('says of each provider whether it is signed in, offers the sign-in, and lists the rest when asked', async () => {
    const { onRun } = page()
    const providers = within(group('Providers'))
    expect(providers.getByText('Signed in')).toBeTruthy()
    expect(providers.getByText('Unknown')).toBeTruthy()
    expect(providers.queryByRole('button', { name: 'Sign in to Anthropic' })).toBeNull()
    expect(providers.getByText('Not set up')).toBeTruthy()
    expect(providers.getByRole('button', { name: 'Set up llama.cpp' })).toBeTruthy()
    expect(providers.queryByText('Groq')).toBeNull()
    await userEvent.click(providers.getByRole('button', { name: 'Show all providers' }))
    await userEvent.click(providers.getByRole('button', { name: 'Sign in to Groq' }))
    expect(onRun).toHaveBeenCalledWith({ command: 'signIn', provider: 'groq' })
  })

  it('sends one change for each switch, and the package that was typed', async () => {
    const { onRun, onChange } = page()
    await userEvent.click(screen.getByRole('switch', { name: 'MCP' }))
    expect(onChange).toHaveBeenLastCalledWith({ extensions: [{ id: 'mcp', on: false }] })
    await userEvent.click(screen.getByRole('checkbox', { name: 'grep' }))
    expect(onChange).toHaveBeenLastCalledWith({ tools: [{ id: 'grep', on: true }] })
    await userEvent.type(screen.getByRole('textbox', { name: 'Package to install' }), ' npm:other {Enter}')
    expect(onRun).toHaveBeenLastCalledWith({ command: 'install', source: 'npm:other' })
    await userEvent.click(screen.getByRole('button', { name: 'Remove npm:demo' }))
    expect(onRun).toHaveBeenLastCalledWith({ command: 'remove', source: 'npm:demo' })
  })

  it('names the wrong line of a file Pi ignores, opens it there, and offers no change of what it holds', async () => {
    const ignored = { ...SETUP.modelsFile, problem: { line: 7, message: 'lab.baseUrl must be a text that is not empty.' } }
    const { onOpenFile } = page({ setup: { ...SETUP, modelsFile: ignored, servers: [] } })
    const servers = within(group('Local servers'))
    expect(servers.getByRole('alert').textContent).toMatch(/Pi skipped models\.json\..*Line 7.*lab\.baseUrl must be/)
    expect(servers.queryByRole('button', { name: 'Add server' })).toBeNull()
    await userEvent.click(servers.getByRole('button', { name: 'Open models.json' }))
    expect(onOpenFile).toHaveBeenCalledWith(ignored.path, 7)
    expect(screen.getByRole('switch', { name: 'MCP' })).toBeTruthy()
  })

  it('says why nothing can be read, and that a host is out of reach', () => {
    page({ setup: null, problem: 'Pi is not installed on this computer.' })
    expect(screen.getByText('Pi is not installed on this computer.')).toBeTruthy()
    expect(screen.queryByText('Loading…')).toBeNull()
  })
})

describe('the server form', () => {
  it('adds a server from a preset, with the models it says it has and its key as a variable', async () => {
    const { onProbe, onSaveServer } = page()
    await userEvent.click(screen.getByRole('button', { name: 'Add server' }))
    const form = within(screen.getByRole('dialog', { name: 'Add server' }))
    await userEvent.selectOptions(form.getByRole('combobox', { name: 'API key' }), 'variable')
    expect((form.getByRole('button', { name: 'Add' }) as HTMLButtonElement).disabled).toBe(true)
    await userEvent.type(form.getByRole('textbox', { name: 'Variable name' }), '$LAB_KEY')
    await userEvent.click(form.getByRole('button', { name: 'Find models' }))
    expect(onProbe).toHaveBeenCalledWith({ id: null, baseUrl: 'http://localhost:11434/v1', api: 'openai-completions', key: '$LAB_KEY' })
    const context = await form.findByRole('textbox', { name: 'Context of new' })
    expect((context as HTMLInputElement).value).toBe('8192')
    await userEvent.type(form.getByRole('textbox', { name: 'Add model by ID' }), 'typed{Enter}')
    await userEvent.click(form.getByRole('checkbox', { name: 'Reasoning of typed' }))
    await userEvent.click(form.getByRole('button', { name: 'Add' }))
    expect(onSaveServer).toHaveBeenCalledWith({
      id: null,
      name: 'Ollama',
      baseUrl: 'http://localhost:11434/v1',
      api: 'openai-completions',
      key: '$LAB_KEY',
      developerRole: false,
      reasoningEffort: false,
      models: [
        { id: 'new', contextWindow: 8192, maxTokens: null, reasoning: false },
        { id: 'typed', contextWindow: null, maxTokens: null, reasoning: true }
      ]
    })
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  })

  it('keeps a key that is written in the file, lists what was found unticked, and stays open when refused', async () => {
    const { onSaveServer } = page()
    onSaveServer.mockResolvedValueOnce('Pi ignores models.json.')
    await userEvent.click(screen.getByRole('button', { name: 'Edit Lab' }))
    const form = within(screen.getByRole('dialog', { name: 'Edit Lab' }))
    expect((form.getByRole('combobox', { name: 'API key' }) as HTMLSelectElement).selectedOptions[0]?.textContent).toBe('Keep saved key')
    await userEvent.click(form.getByRole('button', { name: 'Find models' }))
    expect(((await form.findByRole('checkbox', { name: 'new' })) as HTMLInputElement).checked).toBe(false)
    await userEvent.click(form.getByRole('button', { name: 'Save' }))
    expect(onSaveServer).toHaveBeenCalledWith(expect.objectContaining({ id: 'lab', key: null, baseUrl: LAB.baseUrl, models: LAB.models }))
    expect((await form.findByRole('alert')).textContent).toContain('Pi ignores models.json.')
  })

  it('leaves what a proxied provider of Pi’s own does not have as it is', async () => {
    const proxied: PiServer = { ...LAB, id: 'anthropic', name: 'anthropic', api: '', key: { kind: 'none' }, developerRole: true, reasoningEffort: true, models: [] }
    const { onSaveServer } = page({ setup: { ...SETUP, servers: [proxied] } })
    await userEvent.click(screen.getByRole('button', { name: 'Edit anthropic' }))
    const form = within(screen.getByRole('dialog', { name: 'Edit anthropic' }))
    expect((form.getByRole('combobox', { name: 'API' }) as HTMLSelectElement).selectedOptions[0]?.textContent).toBe('Default')
    await userEvent.click(form.getByRole('button', { name: 'Save' }))
    expect(onSaveServer).toHaveBeenCalledWith(expect.objectContaining({ id: 'anthropic', api: '', key: null, models: [] }))
  })
})
