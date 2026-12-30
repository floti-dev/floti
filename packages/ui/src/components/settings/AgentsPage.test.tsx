import { screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { settingEntry } from '@floti/core/types'
import { renderSettings } from './settings.testkit'

const limit = (name: string): HTMLInputElement => screen.getByRole('textbox', { name })
const enter = async (name: string, value: string): Promise<void> => {
  await userEvent.clear(limit(name))
  await userEvent.type(limit(name), value)
  await userEvent.tab()
}

describe('Settings > Agents', () => {
  it('switches whether sessions start agents, and rests the limits while they do not', async () => {
    const { props, rerender } = renderSettings({ section: 'agents' })
    await userEvent.click(screen.getByRole('switch', { name: 'Let sessions start agents' }))
    expect(props.onSessionAgentsChange).toHaveBeenCalledWith(false)
    rerender({ sessionAgents: false })
    for (const field of screen.getAllByRole('textbox')) expect(field).toHaveProperty('disabled', true)
    // As they were left, for when agents are on again.
    expect(limit('Agents per session').value).toBe('4')
  })

  it('says beside the switch that a profile can turn it off', () => {
    renderSettings({ section: 'agents' })
    expect(within(document.querySelector<HTMLElement>('[data-settings-row=sessionAgents]')!).getByText('A profile can turn this off for its sessions.')).toBeTruthy()
  })

  it('S16, S20: shows each limit with its value, those at one time first', () => {
    const { rerender } = renderSettings({ section: 'agents' })
    const shown = (): (string | null)[][] => screen.getAllByRole('textbox').map((field) => [field.getAttribute('aria-label'), (field as HTMLInputElement).value])
    expect(shown()).toEqual([
      ['Agents on this computer', '8'],
      ['Agents per session', '4'],
      ['Commands per session', '4'],
      ['Total agents started', '16'],
      ['Agent levels', '2']
    ])
    rerender({
      agentLimits: { agentChildrenPerParent: 6, agentCommandsPerParent: 9, agentSessionsPerHost: 12, agentDepth: 3, agentStartsPerParent: 40 }
    })
    expect(shown().map(([, value]) => value)).toEqual(['12', '6', '9', '40', '3'])
  })

  it('S16: keeps a number typed or stepped, for each limit, and writes only what changed', async () => {
    const { props } = renderSettings({ section: 'agents' })
    await enter('Agents per session', '6')
    await enter('Commands per session', '3')
    await enter('Agents on this computer', '20')
    await enter('Agent levels', '3')
    await userEvent.click(screen.getByRole('button', { name: 'Increase total agents started' }))
    expect(props.onAgentLimitsChange).toHaveBeenCalledTimes(5)
    for (const patch of [{ agentChildrenPerParent: 6 }, { agentCommandsPerParent: 3 }, { agentSessionsPerHost: 20 }, { agentDepth: 3 }, { agentStartsPerParent: 17 }]) {
      expect(props.onAgentLimitsChange).toHaveBeenCalledWith(patch)
    }
    await userEvent.click(limit('Agent levels'))
    await userEvent.tab()
  })

  it('S16: brings a number outside what the host accepts to its nearest end, and drops a word', async () => {
    const { props } = renderSettings({ section: 'agents' })
    await enter('Agents per session', '0')
    expect(props.onAgentLimitsChange).toHaveBeenLastCalledWith({ agentChildrenPerParent: 1 })
    await enter('Agent levels', '99')
    expect(props.onAgentLimitsChange).toHaveBeenLastCalledWith({ agentDepth: 8 })
    await enter('Agents on this computer', 'many')
    expect(limit('Agents on this computer').value).toBe('8')
    expect(props.onAgentLimitsChange).toHaveBeenCalledTimes(2)
  })

  it('draws what two levels come to, and says it for others', () => {
    const { props, rerender } = renderSettings({ section: 'agents' })
    const levels = (): string => document.querySelector('[data-settings-agent-levels]')?.textContent ?? ''
    expect(levels()).toBe('Your session starts a reviewer, who starts a tester.')
    rerender({ agentLimits: { ...props.agentLimits, agentDepth: 1 } })
    expect(levels()).not.toBe('')
    expect(levels()).not.toContain('tester')
  })

  it('opens the roles, with how many there are, and Session permissions', async () => {
    const { props } = renderSettings({ section: 'agents' })
    await userEvent.click(screen.getByRole('button', { name: /^Roles\s*5$/ }))
    expect(props.agentsOverview?.onOpen).toHaveBeenCalledTimes(1)
    await userEvent.click(screen.getByRole('button', { name: 'Session permissions' }))
    expect(props.onShowSection).toHaveBeenCalledWith('permissions')
  })
})

describe('Settings > Agents > Session permissions', () => {
  it('shows its four, on by default, in the settings table’s words, and writes each', async () => {
    const { props } = renderSettings({ section: 'permissions' })
    const all = [
      ['sessionMcp', props.onSessionMcpChange],
      ['desktopMcp', props.onDesktopMcpChange],
      ['artifacts', props.onArtifactsChange],
      ['browserMcp', props.onBrowserMcpChange]
    ] as const
    const switches = screen.getAllByRole('switch')
    expect(switches.map((each) => [each.getAttribute('aria-label'), each.getAttribute('aria-checked')])).toEqual(all.map(([key]) => [settingEntry(key).label, 'true']))
    expect(screen.getByText('Includes past conversations and permission to send messages or stop sessions.')).toBeTruthy()
    expect(screen.queryByText(/profile/)).toBeNull()
    for (const [key, onChange] of all) {
      await userEvent.click(screen.getByRole('switch', { name: settingEntry(key).label }))
      expect(onChange).toHaveBeenCalledWith(false)
    }
  })

  it('keeps what the browser permission lets sessions do beside it', () => {
    renderSettings({ section: 'permissions' })
    const row = document.querySelector<HTMLElement>('[data-settings-row=browserMcp]')!
    expect(within(row).getByText('Sessions can use their own pages and any you share with them.')).toBeTruthy()
  })
})
