import type { JSX } from 'react'
import {
  AGENT_CHILDREN_PER_PARENT,
  AGENT_COMMANDS_PER_PARENT,
  AGENT_DEPTH,
  AGENT_SESSIONS_PER_HOST,
  AGENT_STARTS_PER_PARENT
} from '@floti/core/types'
import { Action, Divider, Group, NumberField, Row, UnknownValue } from '../SettingsKit'
import { isUnknown, type AgentsOverview, type AgentLimitSettings, type SettingsPaneProps } from './data'
import { labelOf, hintOf, dataHook, type SettingRow } from './rows'

/** The limits on a family of agents, in their order, with the hook a driver reaches each by. */
const LIMITS: readonly {
  key: keyof AgentLimitSettings
  bounds: { min: number; max: number }
  mark: string
}[] = [
  { key: 'agentChildrenPerParent', bounds: AGENT_CHILDREN_PER_PARENT, mark: 'data-settings-agent-children-per-parent' },
  { key: 'agentCommandsPerParent', bounds: AGENT_COMMANDS_PER_PARENT, mark: 'data-settings-agent-commands-per-parent' },
  { key: 'agentSessionsPerHost', bounds: AGENT_SESSIONS_PER_HOST, mark: 'data-settings-agent-sessions-per-host' },
  { key: 'agentDepth', bounds: AGENT_DEPTH, mark: 'data-settings-agent-depth' },
  { key: 'agentStartsPerParent', bounds: AGENT_STARTS_PER_PARENT, mark: 'data-settings-agent-starts-per-parent' }
]

export const AGENTS_ROWS: readonly SettingRow[] = [
  ...LIMITS.map(limitRow)
]

/** Settings > Agents: the picked host's roles, and the limits on the agents its sessions start. */
export function AgentsPage({ data }: { data: SettingsPaneProps }): JSX.Element {
  return (
    <>
      <AgentsGroup overview={data.agentsOverview} />
      <Group name="agent-limits" title="Limits" hint="Sessions you start yourself do not count.">
        {AGENTS_ROWS.map((row, at) => (
          <div key={row.id}>
            {at > 0 && <Divider />}
            {row.draw?.(data)}
          </div>
        ))}
      </Group>
    </>
  )
}

/** The picked host's agents in a sentence, with Open Agents: the section's first row. */
function AgentsGroup({ overview }: { overview: AgentsOverview | undefined }): JSX.Element | null {
  if (overview === undefined) return null
  return (
    <Group name="agents" title="Roles" untitled>
      <Row
        label={
          overview.count === null
            ? `Roles on ${overview.hostName}`
            : `${overview.count} ${overview.count === 1 ? 'role' : 'roles'} on ${overview.hostName}`
        }
        hint={`Instructions and permissions for a session.${overview.folder === null ? '' : ` Files in ${overview.folder}.`}`}
      >
        <span data-settings-agents-open>
          <Action onClick={overview.onOpen}>Open Roles</Action>
        </span>
      </Row>
    </Group>
  )
}

/**
 * A limit on a family of agents, as the picked host keeps it.
 *
 * The host enforces every number, whether or not a window is open, and
 * sessions the user starts count toward none of them. A limit is a whole
 * number inside the range the host accepts, so a value outside it is brought
 * to the nearest end rather than refused by the host after the fact.
 */
function limitRow({ key, bounds, mark }: (typeof LIMITS)[number]): SettingRow {
  return {
    id: key,
    keys: [key],
    page: 'agents',
    group: 'Limits',
    label: labelOf(key),
    draw: (data) => (
      <Row label={labelOf(key)} hint={hintOf(key)}>
        {isUnknown(data) ? (
          <UnknownValue />
        ) : (
          <NumberField
            value={data.agentLimits[key]}
            min={bounds.min}
            max={bounds.max}
            label={labelOf(key)}
            {...dataHook(mark, String(data.agentLimits[key]))}
            onCommit={(value) => data.onAgentLimitsChange({ [key]: value })}
          />
        )}
      </Row>
    )
  }
}
