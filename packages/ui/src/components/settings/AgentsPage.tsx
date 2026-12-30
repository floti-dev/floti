import type { JSX, ReactNode } from 'react'
import {
  AGENT_CHILDREN_PER_PARENT,
  AGENT_COMMANDS_PER_PARENT,
  AGENT_DEPTH,
  AGENT_SESSIONS_PER_HOST,
  AGENT_STARTS_PER_PARENT
} from '@floti/core/types'
import { Button } from '../Button'
import { AgentCardIcon, AgentIcon, LayersIcon, SlidersIcon } from '../icons'
import { Group, Row, RowPlace, Stepper, UnknownValue } from '../SettingsKit'
import { isUnknown, type AgentLimitSettings, type SettingsPaneProps } from './data'
import { HostedPage } from './HostedPage'
import { dataHook, drawerOf, hintOf, labelOf, SwitchRow, type SettingRow } from './rows'

export const AGENTS_ROWS: readonly SettingRow[] = [
  {
    id: 'sessionAgents',
    keys: ['sessionAgents'],
    page: 'agents',
    group: 'Agents',
    label: labelOf('sessionAgents'),
    names: ['Let sessions start other agents', 'subagents', 'children'],
    draw: (data) => (
      <SwitchRow
        label={labelOf('sessionAgents')}
        hint={hintOf('sessionAgents')}
        mark="data-settings-session-agents"
        on={data.sessionAgents}
        unknown={isUnknown(data)}
        onChange={data.onSessionAgentsChange}
      />
    )
  },
  limit('agentSessionsPerHost', ['Concurrent agents on this host', 'limit'], 'Limits at one time', AGENT_SESSIONS_PER_HOST, 'data-settings-agent-sessions-per-host'),
  limit('agentChildrenPerParent', ['Concurrent agents per session', 'limit'], 'Limits at one time', AGENT_CHILDREN_PER_PARENT, 'data-settings-agent-children-per-parent'),
  limit('agentCommandsPerParent', ['Concurrent commands per session', 'limit'], 'Limits at one time', AGENT_COMMANDS_PER_PARENT, 'data-settings-agent-commands-per-parent'),
  limit('agentStartsPerParent', ['Total agent starts per session', 'limit'], 'Per session', AGENT_STARTS_PER_PARENT, 'data-settings-agent-starts-per-parent'),
  limit('agentDepth', ['Levels of agents', 'depth', 'limit'], 'Per session', AGENT_DEPTH, 'data-settings-agent-depth'),
  {
    id: 'roles',
    keys: [],
    page: 'agents',
    group: 'Roles and permissions',
    label: 'Roles',
    names: ['agent definitions', 'reviewer'],
    icon: AgentCardIcon,
    shown: ({ agentsOverview }) => agentsOverview !== undefined,
    value: (data) => (isUnknown(data) ? null : data.agentsOverview?.count?.toLocaleString())
  }
]

/** Settings > Agents: whether the picked computer's sessions start agents, and the limits on them. */
export function AgentsPage({ data }: { data: SettingsPaneProps }): JSX.Element {
  const { agentsOverview: roles, onShowSection } = data
  const draw = drawerOf(AGENTS_ROWS, data)
  return (
    <HostedPage data={data} section="agents">
      <Group name="agents" title="Agents" untitled close>
        {draw('sessionAgents')}
      </Group>
      <Group name="agent-limits" title="Limits at one time" close aside="Sessions you start don’t count.">
        {draw('agentSessionsPerHost')}
        {draw('agentChildrenPerParent')}
        {draw('agentCommandsPerParent')}
      </Group>
      <Group name="agent-session-limits" title="Per session" close>
        {draw('agentStartsPerParent')}
        {draw('agentDepth')}
        {!isUnknown(data) && <Levels levels={data.agentLimits.agentDepth} />}
      </Group>
      <Group name="agent-pages" title="Roles and permissions" untitled>
        <div className="flex flex-wrap items-center justify-between gap-2">
          {roles === undefined ? (
            <span />
          ) : (
            <RowPlace id="roles">
              <Button kind="quiet" className="-ml-2 text-fg" data-settings-agents-open icon={<AgentCardIcon width={14} height={14} />} onClick={roles.onOpen}>
                Roles
                {roles.count !== null && <span className="text-fg-muted">{roles.count}</span>}
              </Button>
            </RowPlace>
          )}
          <Button
            kind="quiet"
            className="-mr-2 text-fg"
            data-settings-open="permissions"
            icon={<SlidersIcon width={14} height={14} />}
            onClick={() => onShowSection?.('permissions')}
          >
            Session permissions
          </Button>
        </div>
      </Group>
    </HostedPage>
  )
}

/** What the number of levels comes to: at two, drawn as the sessions it makes. */
function Levels({ levels }: { levels: number }): JSX.Element {
  const part = (icon: ReactNode, text: string): JSX.Element => (
    <span className="flex items-center gap-1.5">
      {icon}
      {text}
    </span>
  )
  return (
    <p data-settings-agent-levels className="flex min-h-[27px] flex-wrap items-center gap-x-2.5 text-body text-fg-muted">
      {levels === 2 ? (
        <>
          {part(<LayersIcon width={14} height={14} />, 'Your session')} <span className="text-fg-subtle">starts</span>{' '}
          {part(<AgentIcon width={14} height={14} />, 'a reviewer,')} <span className="text-fg-subtle">who starts</span>{' '}
          {part(<AgentIcon width={14} height={14} />, 'a tester.')}
        </>
      ) : (
        hintOf('agentDepth', levels)
      )}
    </p>
  )
}

/**
 * A limit on the agents of the picked computer. Its host enforces it, whether
 * or not a window is open, and takes a whole number inside its bounds.
 */
function limit(key: keyof AgentLimitSettings, names: readonly string[], group: string, bounds: { min: number; max: number }, mark: string): SettingRow {
  return {
    id: key,
    keys: [key],
    page: 'agents',
    group,
    label: labelOf(key),
    names,
    draw: (data) => (
      <Row label={labelOf(key)} hint={key === 'agentDepth' ? undefined : hintOf(key)}>
        {isUnknown(data) ? (
          <UnknownValue />
        ) : (
          <Stepper
            value={data.agentLimits[key]}
            min={bounds.min}
            max={bounds.max}
            label={labelOf(key)}
            disabled={!data.sessionAgents}
            {...dataHook(mark, String(data.agentLimits[key]))}
            onChange={(value) => data.onAgentLimitsChange({ [key]: value })}
          />
        )}
      </Row>
    )
  }
}
