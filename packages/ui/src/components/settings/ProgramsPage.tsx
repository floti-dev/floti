import type { JSX } from 'react'
import { agentHasTestedRange, type AgentSetup, type DetectedShell } from '@floti/core/types'
import { cn } from '../../lib/cn'
import { Action, Actions, Divider, Fact, Group, Row, Select, UnknownValue, Verdict } from '../SettingsKit'
import { RefreshIcon } from '../icons'
import { TypedPathField } from './TypedPathField'
import { isUnknown, THIS_PC, type SettingsHostView, type SettingsPaneProps } from './data'
import { labelOf, hintOf, NOTHING, drawerOf, type SettingRow } from './rows'

export const PROGRAMS_ROWS: readonly SettingRow[] = [
  { id: 'backendPaths', keys: ['backendPaths'], page: 'programs', group: 'Program locations', label: labelOf('backendPaths') },
  {
    id: 'terminalShell',
    keys: ['terminalShell'],
    page: 'programs',
    group: 'Shell',
    label: labelOf('terminalShell'),
    draw: (data) => (
      <ShellRow
        unknown={isUnknown(data)}
        shell={data.terminalShell}
        onChange={data.onTerminalShellChange}
        shells={data.shells}
        onLocate={data.onLocateShell}
        onShellPath={data.onShellPath}
      />
    )
  }
]

/** Settings > Programs: where the picked host finds each program, and the shell its terminals run. */
export function ProgramsPage({ data }: { data: SettingsPaneProps }): JSX.Element {
  const draw = drawerOf(PROGRAMS_ROWS, data)
  return (
    <>
      <AgentProgramsGroup
        host={data.host ?? THIS_PC}
        unknown={isUnknown(data)}
        agents={data.agents}
        statusError={data.statusError ?? null}
        checking={data.checking}
        onRecheck={data.onRecheck}
        onLocate={data.onLocateAgent}
        onClearOverride={data.onClearAgentOverride}
      />
      <Group name="shell" title={labelOf('terminalShell')} hint={hintOf('terminalShell')}>
        {draw('terminalShell')}
      </Group>
    </>
  )
}

/**
 * Every agent the picked host has, in its order, each with where it found the
 * agent's program, what version it is and the config it reads. One whose
 * program is missing is listed as not installed. "Could not look" is Unknown,
 * never "not found".
 */
function AgentProgramsGroup({
  host,
  unknown,
  agents,
  statusError,
  checking,
  onRecheck,
  onLocate,
  onClearOverride
}: {
  host: SettingsHostView
  unknown: boolean
  agents: readonly AgentSetup[] | null
  statusError: string | null
  checking: boolean
  onRecheck: () => void
  onLocate: ((backend: string) => void) | undefined
  onClearOverride: (backend: string) => void
}): JSX.Element {
  // A host that cannot be read shows nothing it said before: Unknown.
  const shown = unknown ? null : agents
  return (
    <Group name="agent-programs" title={labelOf('backendPaths')} hint={hintOf('backendPaths')}>
      {shown === null ? (
        <Verdict
          tone="todo"
          text={unknown ? 'Unknown' : statusError === null ? 'Looking…' : `Unknown: ${statusError}`}
        />
      ) : shown.length === 0 ? (
        <Verdict tone="todo" text={`${host.remote ? host.name : 'This PC'}’s host has no programs.`} />
      ) : (
        shown.map((agent, index) => (
          <div key={agent.id}>
            {index > 0 && <Divider />}
            <AgentBlock
              host={host}
              agent={agent}
              checking={checking}
              onLocate={onLocate}
              onClearOverride={onClearOverride}
            />
          </div>
        ))
      )}
      {shown !== null && statusError !== null && (
        <p data-settings-status-error className="mt-2 text-meta text-warn">
          Could not check again: {statusError}
        </p>
      )}
      <Actions>
        <Action data-settings-recheck onClick={onRecheck} disabled={checking || unknown}>
          <RefreshIcon className={cn(checking && 'animate-spin')} />
          Check again
        </Action>
      </Actions>
    </Group>
  )
}

/** One agent of the host's: its verdict, its program, version and config, and what can be done about them. */
function AgentBlock({
  host,
  agent,
  checking,
  onLocate,
  onClearOverride
}: {
  host: SettingsHostView
  agent: AgentSetup
  checking: boolean
  onLocate: ((backend: string) => void) | undefined
  onClearOverride: (backend: string) => void
}): JSX.Element {
  const found = agent.path !== null && agent.version !== null
  const overridden = agent.source === 'setting'
  const untested = found && agentHasTestedRange(agent) && !agent.tested
  return (
    <div data-settings-agent={agent.id} className="pb-1 not-first:mt-6">
      <h4 data-settings-agent-name className="mb-1.5 text-strong text-fg">
        {agent.name}
      </h4>
      <Verdict
        tone={found ? (untested ? 'warn' : 'ok') : 'warn'}
        text={
          found
            ? overridden
              ? 'Set by you'
              : `Found on ${host.remote ? host.name : 'this PC'}`
            : agent.path !== null
              ? (agent.error ?? 'Found, but it did not report its version.')
              : `Not installed. ${agent.error ?? ''}`.trim()
        }
      />
      <dl className="mt-2.5 space-y-1.5">
        <Fact label="Path">
          <span data-settings-agent-path title={agent.path ?? ''}>
            {agent.path ?? NOTHING}
          </span>
        </Fact>
        <Fact label="Version">
          <span data-settings-agent-version>{agent.version ?? NOTHING}</span>
        </Fact>
        <Fact label="Config">
          <span data-settings-agent-config title={agent.configDir ?? ''}>
            {agent.configDir ?? NOTHING}
          </span>
        </Fact>
      </dl>

      {untested && (
        <p
          data-settings-version-warning
          className="mt-3 rounded-field bg-notice-warn px-3 py-2 text-secondary text-warn"
        >
          Floti is tested with {agent.name} {agent.testedRange.min} up to {agent.testedRange.max}. Some options may not
          work with this version.
        </p>
      )}

      <Actions>
        <Action
          data-settings-locate
          onClick={() => onLocate?.(agent.id)}
          disabled={onLocate === undefined || checking}
          title={onLocate === undefined ? `The file picker cannot browse ${host.name}` : undefined}
        >
          Locate…
        </Action>
        <Action
          data-settings-clear-agent
          onClick={() => onClearOverride(agent.id)}
          disabled={!overridden}
          title={
            overridden
              ? 'Use the program Floti found'
              : 'Already using the detected program'
          }
        >
          Clear override
        </Action>
      </Actions>
    </div>
  )
}

/** The shell a project pane opens on the picked host: one it found, one chosen by hand, or detect. */
function ShellRow({
  unknown,
  shell,
  onChange,
  shells,
  onLocate,
  onShellPath
}: {
  unknown: boolean
  shell: string | null
  onChange: (path: string | null) => void
  shells: DetectedShell[]
  onLocate: (() => void) | undefined
  onShellPath: (path: string) => Promise<string | null>
}): JSX.Element {
  // A shell picked by hand may not be one of the detected ones, and dropping it
  // out of the list would make the picker show "Detect automatically" for a
  // setting that is doing no such thing.
  const shellOptions =
    shell !== null && !shells.some((each) => sameFile(each.path, shell))
      ? [...shells, { path: shell, name: fileName(shell), label: 'Set by you', args: [] }]
      : shells
  return unknown ? (
  <Row label={labelOf('terminalShell')}>
    <UnknownValue />
  </Row>
) : (
  <div className="flex flex-col items-stretch gap-1.5">
    <div className="flex items-center gap-2">
      <Select
        value={shell ?? ''}
        label={labelOf('terminalShell')}
        data-settings-terminal-shell={shell ?? ''}
        onChange={(value) => onChange(value === '' ? null : value)}
      >
        <option value="">Detect automatically</option>
        {shellOptions.map((each) => (
          <option key={each.path} value={each.path}>
            {each.name} - {each.label}
          </option>
        ))}
      </Select>
      {onLocate !== undefined && (
        <Action data-settings-terminal-shell-locate onClick={onLocate}>
          Choose…
        </Action>
      )}
    </div>
    <TypedPathField
      label="Shell path"
      placeholder="Or type the full path to a shell"
      action="Use"
      mark="data-settings-terminal-shell"
      onPath={onShellPath}
    />
  </div>
)
}

const sameFile = (a: string, b: string): boolean => a.toLowerCase() === b.toLowerCase()
const fileName = (path: string): string => path.split(/[\\/]/).pop() ?? path
