import { act, fireEvent, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  EMPTY_INVENTORY,
  type EffectiveEntry,
  type EffectiveMcpServer,
  type InstalledBackend,
  type Profile,
  type ProfileDraft,
  type Project
} from '@floti/core/types'
import { LocalModelsContext } from './LocalModelsContext'
import { LOCAL_STATE, localModel } from './settings/localModels.testkit'
import { ProfileEditor, type ProfileEditorProps, type ProfilePrediction } from './ProfileEditor'

const HUB = 'C:\\work\\hub'
const TOOLS = 'C:\\work\\hub\\repos\\tools'
const DOCS = 'C:\\work\\hub\\repos\\docs'

const project = (path: string, name: string, kind: Project['kind']): Project => ({
  path,
  name,
  kind,
  workspacePath: HUB,
  hasClaudeDir: true,
  inventory: EMPTY_INVENTORY,
  git: null
})

/** What a scan of a workspace with two repositories hands the form. */
const PROJECTS = [project(HUB, 'hub', 'workspace'), project(TOOLS, 'tools', 'repo'), project(DOCS, 'docs', 'repo')]

const BLANK: ProfileDraft = {
  name: '',
  root: '',
  overlays: [],
  access: [],
  models: {},
  efforts: {},
  permissionMode: null,
  agent: null,
  mcp: [],
  openingPrompt: null,
  pinnedOrder: null,
  backend: null
}

const agent =(invocation: string, namespace: string | null): EffectiveEntry => ({
  invocation,
  name: invocation.split(':').at(-1) ?? invocation,
  source: namespace === null ? 'cwd' : 'overlay',
  namespace,
  origin: namespace === null ? HUB : TOOLS,
  path: '',
  description: null
})

const server = (name: string): EffectiveMcpServer => ({
  name,
  scope: 'project',
  file: `${HUB}\\.mcp.json`,
  config: '{}',
  transport: 'stdio',
  approved: true,
  approvedBy: null,
  shadowedBy: null
})

/**
 * The effective view, as `config:effective` would answer it: the root's own
 * agent, the composed overlay's under its namespace, and the root's servers.
 */
function predictor(): ProfileEditorProps['predict'] {
  return vi.fn((_root: string, overlays: string[]): Promise<ProfilePrediction> =>
    Promise.resolve({
      agents: [agent('planner', null), ...(overlays.includes(TOOLS) ? [agent('tools:reviewer', 'tools')] : [])],
      mcpServers: [server('docs-search'), server('tracker')]
    })
  )
}

const CLAUDE: InstalledBackend = {
  id: 'claude-code',
  name: 'Claude Code',
  models: ['opus', 'sonnet', 'haiku', 'fable'],
  efforts: ['low', 'medium', 'high', 'xhigh', 'max'],
  auto: true
}
const OTHER: InstalledBackend = {
  id: 'other-agent',
  name: 'Other Agent',
  models: ['small', 'large'],
  efforts: ['low', 'medium', 'high'],
  auto: false
}

function renderEditor(overrides: Partial<ProfileEditorProps> = {}) {
  const props: ProfileEditorProps = {
    initial: BLANK,
    projects: PROJECTS,
    predict: predictor(),
    onSave: vi.fn(),
    onCancel: vi.fn(),
    ...overrides
  }
  render(<ProfileEditor {...props} />)
  return props
}

/** Lets the editor's debounced prediction run and land. */
const settle = (): Promise<void> =>
  act(async () => {
    await vi.advanceTimersByTimeAsync(300)
  })

/*
 * Interactions go through `fireEvent` rather than `user-event`: the prediction
 * is debounced on a timer, the clock here is fake, and Testing Library's async
 * wrapper around every `user-event` call waits on a real `setTimeout(0)`.
 */
const type = (name: string, value: string): void => {
  fireEvent.change(screen.getByRole('textbox', { name }), { target: { value } })
}
const choose = (name: string, value: string): void => {
  fireEvent.change(screen.getByRole('combobox', { name }), { target: { value } })
}
const chooseModel = (name: string): void => {
  fireEvent.click(screen.getByRole('combobox', { name: 'Model' }))
  fireEvent.click(within(screen.getByRole('listbox', { name: 'Models' })).getByRole('option', { name }))
}
/** What the Model picker lists; it is closed again after. */
const models = (): string[] => {
  const field = screen.getByRole('combobox', { name: 'Model' })
  fireEvent.click(field)
  const rows = within(screen.getByRole('listbox', { name: 'Models' })).getAllByRole('option')
  const names = rows.map((row) => row.textContent ?? '')
  fireEvent.click(field)
  return names
}
const tick = (name: string): void => {
  fireEvent.click(screen.getByRole('checkbox', { name }))
}
const checked = (name: string): boolean => (screen.getByRole('checkbox', { name }) as HTMLInputElement).checked

const optionsOf = (name: string): string[] =>
  within(screen.getByRole('combobox', { name })).getAllByRole('option').map((option) => option.textContent ?? '')

describe('ProfileEditor', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })
  afterEach(() => {
    vi.useRealTimers()
  })

  it('offers every discovered project to compose or grant, with the workspace root marked', () => {
    renderEditor()
    expect(screen.getByRole('dialog', { name: 'New profile' })).toBeTruthy()
    for (const name of ['hub', 'tools', 'docs']) {
      expect(screen.getByRole('checkbox', { name: `Include tools from ${name}` })).toBeTruthy()
      expect(screen.getByRole('checkbox', { name: `Allow file access to ${name}` })).toBeTruthy()
    }
    expect(screen.getAllByText('workspace root')).toHaveLength(1)
  })

  it('saves the name, root, model, opening prompt, overlays and access it was given', () => {
    const props = renderEditor({ backends: [CLAUDE] })

    type('Profile name', '  hub dev ')
    type('Folder', HUB)
    tick('Include tools from tools')
    tick('Allow file access to docs')
    chooseModel('sonnet')
    type('First message', '/recap')
    fireEvent.click(screen.getByRole('button', { name: 'Save and start' }))

    expect(props.onSave).toHaveBeenCalledWith({
      ...BLANK,
      name: 'hub dev',
      root: HUB,
      overlays: [TOOLS],
      access: [TOOLS, DOCS],
      models: { 'claude-code': 'sonnet' },
      openingPrompt: '/recap'
    })
  })

  describe('Let sessions start agents', () => {
    it('is on for a new profile, and a profile saved with it on has no choice stored', () => {
      const props = renderEditor({ initial: { ...BLANK, name: 'Hub', root: HUB } })
      expect(checked('Let sessions start agents')).toBe(true)
      fireEvent.click(screen.getByRole('button', { name: 'Save and start' }))
      expect(props.onSave).toHaveBeenCalledTimes(1)
      expect(vi.mocked(props.onSave).mock.calls[0]?.[0]).not.toHaveProperty('sessionAgents')
    })

    it('S3: saves the choice to turn it off, and no other field changes with it', () => {
      const props = renderEditor({ initial: { ...BLANK, name: 'Hub', root: HUB } })
      tick('Let sessions start agents')
      expect(checked('Let sessions start agents')).toBe(false)
      fireEvent.click(screen.getByRole('button', { name: 'Save and start' }))
      expect(props.onSave).toHaveBeenCalledWith({ ...BLANK, name: 'Hub', root: HUB, sessionAgents: false })
    })

    it('shows a profile that turned it off as off, keeps the choice when saved again, and drops it when turned on', () => {
      const props = renderEditor({ initial: { ...BLANK, name: 'No agents', root: HUB, sessionAgents: false } })
      expect(checked('Let sessions start agents')).toBe(false)
      fireEvent.click(screen.getByRole('button', { name: 'Save and start' }))
      expect(props.onSave).toHaveBeenLastCalledWith(expect.objectContaining({ sessionAgents: false }))

      tick('Let sessions start agents')
      expect(checked('Let sessions start agents')).toBe(true)
      fireEvent.click(screen.getByRole('button', { name: 'Save and start' }))
      expect(vi.mocked(props.onSave).mock.calls.at(-1)?.[0]).not.toHaveProperty('sessionAgents')
    })

    it('says what it covers, and that Settings can turn the tools off for every session', () => {
      renderEditor()
    expect(screen.getByText('Only while it is on in Settings › Agents › Session permissions.')).toBeTruthy()
    })
  })

  describe('Remote Control', () => {
    it('is off for a new profile, and a profile saved with it off has no choice stored', () => {
      const props = renderEditor({ initial: { ...BLANK, name: 'Hub', root: HUB } })
      expect(checked('Remote Control')).toBe(false)
      fireEvent.click(screen.getByRole('button', { name: 'Save and start' }))
      expect(vi.mocked(props.onSave).mock.calls[0]?.[0]).not.toHaveProperty('remoteControl')
    })

    it('S20: saves the choice to turn it on, and no other field changes with it', () => {
      const props = renderEditor({ initial: { ...BLANK, name: 'Hub', root: HUB } })
      tick('Remote Control')
      expect(checked('Remote Control')).toBe(true)
      fireEvent.click(screen.getByRole('button', { name: 'Save and start' }))
      expect(props.onSave).toHaveBeenCalledWith({ ...BLANK, name: 'Hub', root: HUB, remoteControl: true })
    })

    it('S20: shows a profile that turned it on as on, keeps the choice when saved again, and drops it when turned off', () => {
      const props = renderEditor({ initial: { ...BLANK, name: 'Remote', root: HUB, remoteControl: true } })
      expect(checked('Remote Control')).toBe(true)
      fireEvent.click(screen.getByRole('button', { name: 'Save and start' }))
      expect(props.onSave).toHaveBeenLastCalledWith(expect.objectContaining({ remoteControl: true }))

      tick('Remote Control')
      expect(checked('Remote Control')).toBe(false)
      fireEvent.click(screen.getByRole('button', { name: 'Save and start' }))
      expect(vi.mocked(props.onSave).mock.calls.at(-1)?.[0]).not.toHaveProperty('remoteControl')
    })

    it('does not change Let sessions start agents', () => {
      renderEditor()
      tick('Remote Control')
      expect(checked('Let sessions start agents')).toBe(true)
    })
  })

  it('ticks file access when tools are included, and Access can be unticked after', () => {
    renderEditor()
    expect(checked('Allow file access to tools')).toBe(false)

    tick('Include tools from tools')
    expect(checked('Allow file access to tools')).toBe(true)

    tick('Allow file access to tools')
    expect(checked('Allow file access to tools')).toBe(false)
    expect(checked('Include tools from tools')).toBe(true)
  })

  it('asks for a root before offering agents or MCP servers, rather than an empty list', async () => {
    const props = renderEditor()
    await settle()

    expect(screen.getByText('Choose a folder to see available servers.')).toBeTruthy()
    expect(screen.getByText('Choose a folder to see available roles.')).toBeTruthy()
    expect(screen.queryAllByRole('checkbox', { name: /^MCP server/ })).toEqual([])
    expect(optionsOf('Role')).toEqual(['Default'])
    expect(props.predict).not.toHaveBeenCalled()
  })

  it('offers the root’s agents, and a composed overlay’s under its namespace', async () => {
    const props = renderEditor({ initial: { ...BLANK, root: HUB } })
    await settle()
    expect(optionsOf('Role')).toEqual(['Default', 'planner'])

    tick('Include tools from tools')
    await settle()
    expect(optionsOf('Role')).toEqual(['Default', 'planner', 'tools:reviewer'])
    // Asked of the backend the profile runs on: Claude Code, the default.
    expect(props.predict).toHaveBeenLastCalledWith(HUB, [TOOLS], 'claude-code')
  })

  it('lists the root’s MCP servers as checkboxes, and has no free-text MCP field', async () => {
    renderEditor({ initial: { ...BLANK, root: HUB } })
    await settle()

    expect(screen.getAllByRole('checkbox', { name: /^MCP server/ }).map((box) => box.getAttribute('aria-label'))).toEqual([
      'MCP server docs-search',
      'MCP server tracker'
    ])
    expect(screen.getAllByRole('textbox').map((box) => box.getAttribute('aria-label'))).toEqual([
      'Profile name',
      'Folder',
      'Filter projects',
      'First message'
    ])
  })

  it('saves the agent picked and the servers ticked', async () => {
    const props = renderEditor({ initial: { ...BLANK, name: 'hub dev', root: HUB } })
    tick('Include tools from tools')
    await settle()

    choose('Role', 'tools:reviewer')
    tick('MCP server tracker')
    fireEvent.click(screen.getByRole('button', { name: 'Save and start' }))

    expect(props.onSave).toHaveBeenCalledWith(
      expect.objectContaining({ agent: 'tools:reviewer', mcp: ['tracker'], overlays: [TOOLS] })
    )
  })

  it('keeps a saved agent and server the root cannot resolve, selected and marked unresolved', async () => {
    const saved: Profile = {
      ...BLANK,
      id: 7,
      name: 'old',
      root: HUB,
      agent: 'ghost:helper',
      mcp: ['gone-server'],
      createdAt: '2026-10-01T00:00:00.000Z',
      updatedAt: '2026-10-01T00:00:00.000Z'
    }
    const props = renderEditor({ initial: saved, onDelete: vi.fn() })
    await settle()

    expect((screen.getByRole('combobox', { name: 'Role' }) as HTMLSelectElement).value).toBe('ghost:helper')
    expect(optionsOf('Role')).toContain('ghost:helper (not found)')
    expect(screen.getByText(/This folder has no role called/).textContent).toBe(
      'This folder has no role called ghost:helper.'
    )
    const gone = screen.getByRole('checkbox', { name: 'MCP server gone-server' })
    expect((gone as HTMLInputElement).checked).toBe(true)
    expect(within(gone.closest('label') as HTMLElement).getByText('not found')).toBeTruthy()

    fireEvent.click(screen.getByRole('button', { name: 'Save changes' }))
    expect(props.onSave).toHaveBeenCalledWith(expect.objectContaining({ agent: 'ghost:helper', mcp: ['gone-server'] }))
  })

  describe('Pi’s options', () => {
    const PI: InstalledBackend = {
      id: 'pi',
      name: 'Pi',
      models: ['openai/gpt', 'anthropic/claude'],
      efforts: [],
      auto: false
    }
    const pi = { extensions: ['npm:pi-notes'], tools: ['-bash'], models: ['openai/gpt'] }
    const save = (): void => {
      fireEvent.click(screen.getByRole('button', { name: /^Save/ }))
    }

    it('shows them for Pi alone, unfolded where one is set, and keeps them while another program is picked', () => {
      const { onSave } = renderEditor({ backends: [CLAUDE, PI], initial: { ...BLANK, name: 'Notes', root: HUB, backend: 'pi', pi } })
      expect(screen.getByRole('group', { name: 'Extensions' })).toBeTruthy()
      choose('Program', 'claude-code')
      expect(screen.queryByRole('group', { name: 'Pi options' })).toBeNull()
      save()
      expect(onSave).toHaveBeenLastCalledWith(expect.objectContaining({ backend: 'claude-code', pi }))
      choose('Program', 'pi')
      // Letting go of the last one folds nothing under the pointer; the label does.
      fireEvent.click(screen.getByRole('button', { name: 'Remove npm:pi-notes' }))
      choose('Tool bash', '')
      fireEvent.click(screen.getByRole('combobox', { name: 'Models to cycle' }))
      fireEvent.click(screen.getByRole('option', { name: 'gpt' }))
      expect(screen.getByRole('group', { name: 'Extensions' })).toBeTruthy()
      fireEvent.click(screen.getByRole('button', { name: 'Pi options' }))
      expect(screen.queryByRole('group', { name: 'Extensions' })).toBeNull()
    })

    it('takes extensions as they are typed, tools on or off, and several models in order', () => {
      const { onSave } = renderEditor({ backends: [CLAUDE, PI], initial: { ...BLANK, name: 'Notes', root: HUB, backend: 'pi' } })
      // Folded while none is set.
      expect(screen.queryByRole('group', { name: 'Extensions' })).toBeNull()
      fireEvent.click(screen.getByRole('button', { name: 'Pi options' }))
      type('Add an extension', 'npm:pi-review')
      fireEvent.keyDown(screen.getByRole('textbox', { name: 'Add an extension' }), { key: 'Enter' })
      type('Add an extension', 'git:github.com/example/tools')
      fireEvent.keyDown(screen.getByRole('textbox', { name: 'Add an extension' }), { key: 'Enter' })

      choose('Tool grep', 'on')
      choose('Tool bash', 'off')
      choose('Tool read', 'on')
      choose('Tool read', '')
      type('Add a tool', 'mcp__docs__*')
      fireEvent.keyDown(screen.getByRole('textbox', { name: 'Add a tool' }), { key: 'Enter' })
      expect(screen.getByRole('alert').textContent).toBe('Type one tool’s exact name.')
      type('Add a tool', 'deploy')
      expect(screen.queryByRole('alert')).toBeNull()
      fireEvent.keyDown(screen.getByRole('textbox', { name: 'Add a tool' }), { key: 'Enter' })
      expect((screen.getByRole('combobox', { name: 'Tool deploy' }) as HTMLSelectElement).value).toBe('on')

      fireEvent.click(screen.getByRole('combobox', { name: 'Models to cycle' }))
      const list = screen.getByRole('listbox', { name: 'Models' })
      expect(within(list).queryByRole('option', { name: 'Default' })).toBeNull()
      fireEvent.click(within(list).getByRole('option', { name: 'claude' }))
      fireEvent.click(within(list).getByRole('option', { name: 'gpt' }))
      expect(within(list).getAllByRole('option', { selected: true })).toHaveLength(2)
      expect(screen.getByRole('combobox', { name: 'Models to cycle' }).textContent).toBe('2 models')

      // A pattern is typed, and once taken is a row to let go of.
      fireEvent.change(screen.getByRole('combobox', { name: 'Search or type a model' }), { target: { value: 'openai/*' } })
      fireEvent.click(within(list).getByRole('option', { name: 'Use openai/*' }))
      expect(within(list).getAllByRole('option', { selected: true })).toHaveLength(3)
      fireEvent.click(within(list).getByRole('option', { name: 'openai/*' }))
      expect(within(list).queryByRole('option', { name: 'openai/*' })).toBeNull()

      save()
      expect(onSave).toHaveBeenLastCalledWith(
        expect.objectContaining({
          pi: {
            extensions: ['npm:pi-review', 'git:github.com/example/tools'],
            tools: ['+grep', '-bash', '+deploy'],
            models: ['anthropic/claude', 'openai/gpt']
          }
        })
      )
    })
  })

  describe('Program', () => {
    it('offers Default and the five modes only while the host’s backends are unknown', () => {
      for (const backends of [null, undefined, []]) {
        const { unmount } = render(
          <ProfileEditor
            initial={BLANK}
            backends={backends}
            projects={PROJECTS}
            predict={predictor()}
            onSave={vi.fn()}
            onCancel={vi.fn()}
          />
        )
        expect(screen.queryByRole('combobox', { name: 'Program' })).toBeNull()
        expect(models()).toEqual(['Default', 'Other…'])
        expect(optionsOf('Effort')).toEqual(['Default'])
        expect(optionsOf('Permissions')).toEqual(['Default', 'Plan', 'Ask first', 'Accept edits', 'Don’t ask', 'Bypass permissions'])
        unmount()
      }
    })

    it('keeps a saved backend, model and effort while the host’s backends are unknown, without calling it not installed', () => {
      renderEditor({
        backends: null,
        initial: {
          ...BLANK,
          name: 'Hub',
          root: HUB,
          backend: 'other-agent',
          models: { 'other-agent': 'large' },
          efforts: { 'other-agent': 'high' }
        }
      })
      expect(screen.queryByRole('combobox', { name: 'Program' })).toBeNull()
      expect(models()).toEqual(['Default', 'large', 'Other…'])
      expect(optionsOf('Effort')).toEqual(['Default', 'high'])
    })

    it('offers no Program picker with Claude Code alone, and Claude Code’s lists', () => {
      renderEditor({ backends: [CLAUDE] })
      expect(screen.queryByRole('combobox', { name: 'Program' })).toBeNull()
      expect(models()).toEqual(['Default', 'opus', 'sonnet', 'haiku', 'fable', 'Other…'])
      expect(optionsOf('Permissions')).toEqual(['Default', 'Plan', 'Ask first', 'Accept edits', 'Don’t ask', 'Bypass permissions', 'Auto'])
    })

    it('offers the host’s backends in its order, and the backend chosen decides the other pickers’ lists', () => {
      renderEditor({ backends: [CLAUDE, OTHER] })
      expect(optionsOf('Program')).toEqual(['Default (Claude Code)', 'Claude Code', 'Other Agent'])
      choose('Program', 'other-agent')
      expect(models()).toEqual(['Default', 'small', 'large', 'Other…'])
      expect(optionsOf('Effort')).toEqual(['Default', 'low', 'medium', 'high'])
      expect(optionsOf('Permissions')).toEqual(['Default', 'Plan', 'Ask first', 'Accept edits', 'Don’t ask', 'Bypass permissions'])
    })

    it('shows Role and MCP for Claude Code alone, and keeps their values while hidden', () => {
      const props = renderEditor({
        backends: [CLAUDE, OTHER],
        initial: { ...BLANK, name: 'Hub', root: HUB, agent: 'helper', mcp: ['github'] }
      })
      expect(screen.getByRole('combobox', { name: 'Role' })).toBeTruthy()
      expect(screen.getByText('MCP servers')).toBeTruthy()
      choose('Program', 'other-agent')
      expect(screen.queryByRole('combobox', { name: 'Role' })).toBeNull()
      expect(screen.queryByText('MCP servers')).toBeNull()
      chooseModel('large')
      fireEvent.click(screen.getByRole('button', { name: 'Save and start' }))
      expect(props.onSave).toHaveBeenCalledWith(
        expect.objectContaining({ backend: 'other-agent', models: { 'other-agent': 'large' }, agent: 'helper', mcp: ['github'] })
      )
    })

    it('shows Codex neither Role nor MCP, which a Codex launch does not apply, and asks it nothing', async () => {
      const CODEX: InstalledBackend = {
        id: 'codex',
        name: 'Codex',
        models: ['gpt-6.3-astra'],
        efforts: ['low', 'high'],
        auto: false
      }
      const props = renderEditor({
        backends: [CLAUDE, CODEX],
        initial: { ...BLANK, name: 'Hub', root: HUB, backend: 'codex', agent: 'helper', mcp: ['github'] }
      })
      await settle()
      expect(screen.queryByRole('combobox', { name: 'Role' })).toBeNull()
      expect(screen.queryByText('MCP servers')).toBeNull()
      expect(props.predict).not.toHaveBeenCalled()

      // Back on Claude Code, the pickers are filled from Claude Code's config.
      choose('Program', 'claude-code')
      await settle()
      expect(optionsOf('Role')).toContain('planner')
      expect(props.predict).toHaveBeenLastCalledWith(HUB, [], 'claude-code')
    })

    it('offers a Codex model’s own levels, keeps a Codex-only level across a save, and shows Default for a model that lacks it', () => {
      const CODEX = {
        id: 'codex',
        name: 'Codex',
        models: ['gpt-6.3-astra', 'gpt-6.3-mini'],
        efforts: ['low', 'medium', 'high', 'xhigh', 'max', 'ultra', 'persistent'],
        modelEfforts: { 'gpt-6.3-mini': ['low', 'medium'] },
        auto: true
      }
      const props = renderEditor({
        backends: [CLAUDE, CODEX],
        initial: {
          ...BLANK,
          name: 'Hub',
          root: HUB,
          backend: 'codex',
          models: { codex: 'gpt-6.3-astra' },
          efforts: { codex: 'ultra' }
        }
      })
      const effort = (): string => (screen.getByRole('combobox', { name: 'Effort' }) as HTMLSelectElement).value
      expect(optionsOf('Effort')).toEqual(['Default', 'low', 'medium', 'high', 'xhigh', 'max', 'ultra', 'persistent'])
      expect(effort()).toBe('ultra')
      chooseModel('gpt-6.3-mini')
      expect(optionsOf('Effort')).toEqual(['Default', 'low', 'medium'])
      expect(effort()).toBe('')
      chooseModel('gpt-6.3-astra')
      choose('Effort', 'persistent')
      fireEvent.click(screen.getByRole('button', { name: 'Save and start' }))
      expect(props.onSave).toHaveBeenCalledWith(
        expect.objectContaining({
          backend: 'codex',
          models: { codex: 'gpt-6.3-astra' },
          efforts: { codex: 'persistent' }
        })
      )
    })

    it('keeps each backend’s model and effort: switching shows that backend’s, switching back restores, a clear stays cleared', () => {
      const props = renderEditor({
        backends: [CLAUDE, OTHER],
        initial: {
          ...BLANK,
          name: 'Hub',
          root: HUB,
          backend: 'claude-code',
          models: { 'claude-code': 'opus', 'other-agent': 'small' },
          efforts: { 'claude-code': 'max' }
        }
      })
      const value = (name: string): string => (screen.getByRole('combobox', { name }) as HTMLSelectElement).value
      expect([value('Model'), value('Effort')]).toEqual(['opus', 'max'])
      choose('Program', 'other-agent')
      // Other Agent's own, and Default where it has none: never Claude Code's.
      expect([value('Model'), value('Effort')]).toEqual(['small', ''])
      chooseModel('large')
      choose('Effort', 'medium')
      choose('Program', 'claude-code')
      expect([value('Model'), value('Effort')]).toEqual(['opus', 'max'])
      choose('Effort', '')
      choose('Program', 'other-agent')
      expect([value('Model'), value('Effort')]).toEqual(['large', 'medium'])
      choose('Program', 'claude-code')
      expect(value('Effort')).toBe('')
      fireEvent.click(screen.getByRole('button', { name: 'Save and start' }))
      expect(props.onSave).toHaveBeenCalledWith(
        expect.objectContaining({
          backend: 'claude-code',
          models: { 'claude-code': 'opus', 'other-agent': 'large' },
          efforts: { 'other-agent': 'medium' }
        })
      )
    })

    it('says which agent CLI Default means, and offers that one’s lists on Default', () => {
      renderEditor({ backends: [CLAUDE, OTHER], defaultBackend: 'other-agent' })
      expect(optionsOf('Program')).toEqual(['Default (Other Agent)', 'Claude Code', 'Other Agent'])
      expect(models()).toEqual(['Default', 'small', 'large', 'Other…'])
      expect(screen.queryByRole('combobox', { name: 'Role' })).toBeNull()
      const picker = screen.getByRole('combobox', { name: 'Program' }).closest('label, div')
      expect(picker?.textContent ?? '').not.toContain('Default is Claude Code')
    })

    it('means the first installed agent CLI by Default when the host’s default is not installed', () => {
      renderEditor({ backends: [OTHER, CLAUDE], defaultBackend: 'codex' })
      expect(optionsOf('Program')[0]).toBe('Default (Other Agent)')
      expect(models()).toEqual(['Default', 'small', 'large', 'Other…'])
    })

    it('saves Default as no backend, and keeps a saved backend the host does not have', () => {
      const props = renderEditor({
        backends: [CLAUDE, OTHER],
        initial: { ...BLANK, name: 'Hub', root: HUB, backend: 'retired-agent' }
      })
      expect(optionsOf('Program')).toEqual([
        'Default (Claude Code)',
        'retired-agent (not installed)',
        'Claude Code',
        'Other Agent'
      ])
      expect((screen.getByRole('combobox', { name: 'Program' }) as HTMLSelectElement).value).toBe('retired-agent')
      choose('Program', '')
      fireEvent.click(screen.getByRole('button', { name: 'Save and start' }))
      expect(props.onSave).toHaveBeenCalledWith(expect.objectContaining({ backend: null }))
    })
  })
})

describe('ProfileEditor with a local model', () => {
  it('keeps the choice and says llama.cpp is needed, so nothing edited is lost', () => {
    const models = [...LOCAL_STATE.models, localModel('ollama/writer', 'writer', { server: 'Ollama' })]
    const missing = { ...LOCAL_STATE, models, program: { ...LOCAL_STATE.program, standing: { kind: 'missing' as const } } }
    render(
      <LocalModelsContext.Provider value={{ state: missing, onOpen: () => undefined, onSetUp: null }}>
        <ProfileEditor
          initial={BLANK}
          backends={[{ ...CLAUDE, localModels: true }]}
          projects={PROJECTS}
          predict={predictor()}
          onSave={vi.fn()}
          onCancel={vi.fn()}
        />
      </LocalModelsContext.Provider>
    )
    expect(screen.queryByText(/Needs llama\.cpp/)).toBeNull()
    chooseModel('Finch Code 8BFits your card')
    expect(screen.getByRole('combobox', { name: 'Model' }).textContent).toBe('Finch Code 8B')
    expect(screen.getByText(/Needs llama\.cpp/)).toBeTruthy()
    // A server of the user's runs its own.
    chooseModel('writerOllama')
    expect(screen.queryByText(/Needs llama\.cpp/)).toBeNull()
  })
})
