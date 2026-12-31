import { useState, type JSX } from 'react'
import { agentHasTestedRange, type AgentSetup, type DetectedShell } from '@floti/core/types'
import { cn } from '../../lib/cn'
import { useCopyFeedback, copyPathLabel } from '../../lib/copyFeedback'
import { Button } from '../Button'
import { BackendIcon, CopyIcon, RefreshIcon, WarnIcon } from '../icons'
import { Segmented } from '../Segmented'
import { Fact, Group, Row, RowPlace, Select, UnknownValue } from '../SettingsKit'
import { hostOf, isUnknown, type SettingsPaneProps } from './data'
import { HostedPage } from './HostedPage'
import { LOCAL_MODELS_ROWS } from './localModelsRows'
import { labelOf, hintOf, drawerOf, type SettingRow } from './rows'
import { TypedPathField } from './TypedPathField'

export const PROGRAMS_ROWS: readonly SettingRow[] = [
  {
    id: 'backendPaths',
    keys: ['backendPaths'],
    page: 'programs',
    group: 'Program locations',
    label: labelOf('backendPaths'),
    names: ['Claude Code', 'Codex', 'Antigravity', 'Pi', 'OpenCode', 'version', 'path', 'install'],
    value: (data) => (isUnknown(data) || data.agents === null ? null : `${String(data.agents.filter(isFound).length)} found`)
  },
  {
    id: 'pi',
    keys: [],
    page: 'programs',
    group: 'Program locations',
    label: 'Pi settings',
    names: ['providers', 'local servers', 'favorite models', 'packages', 'extensions'],
    opens: 'pi',
    shown: (data) => !isUnknown(data) && data.agents?.some(isPiThere) === true
  },
  ...LOCAL_MODELS_ROWS,
  {
    id: 'terminalShell',
    keys: ['terminalShell'],
    page: 'programs',
    group: 'Terminal shell',
    label: labelOf('terminalShell'),
    names: ['Shell', 'PowerShell', 'bash', 'zsh'],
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

/** Settings > Programs: where the picked computer finds each program, and the shell its terminals run. */
export function ProgramsPage({ data }: { data: SettingsPaneProps }): JSX.Element {
  const { checking, onRecheck, statusError = null, onClearAgentOverride, onLocateAgent, onShowSection } = data
  const host = hostOf(data)
  const unknown = isUnknown(data)
  const [picked, setPicked] = useState<string | null>(null)
  // A computer that cannot be read shows nothing it said before.
  const agents = unknown ? null : data.agents
  const shown = agents?.find((agent) => agent.id === picked) ?? agents?.find(isFound) ?? agents?.[0] ?? null
  const firstMissing = onLocateAgent === undefined ? undefined : agents?.find((agent) => agent.path === null)?.id
  const draw = drawerOf(PROGRAMS_ROWS, data)
  return (
    <HostedPage data={data} section="programs">
      <Group
        name="agent-programs"
        title={labelOf('backendPaths')}
        aside={
          <Button
            kind="quiet"
            className="-mr-2"
            data-settings-recheck
            disabled={checking || unknown}
            icon={<RefreshIcon width={14} height={14} className={cn(checking && 'animate-spin')} />}
            onClick={onRecheck}
          >
            Check again
          </Button>
        }
      >
        <RowPlace id="backendPaths">
          {agents === null || agents.length === 0 ? (
            <p data-settings-programs-none className="flex min-h-[38px] items-center text-body text-fg-muted">
              {unknown
                ? 'Unknown'
                : agents !== null
                  ? `No programs on ${host.name}.`
                  : statusError === null
                    ? 'Checking…'
                    : `Unknown. Couldn’t check programs on ${host.name}. ${statusError}`}
            </p>
          ) : (
            <ul className="m-0 list-none p-0">
              {agents.map((agent) => (
                <ProgramRow
                  key={agent.id}
                  agent={agent}
                  selected={agent === shown}
                  main={agent.id === firstMissing}
                  checking={checking}
                  onPick={() => setPicked(agent.id)}
                  onLocate={onLocateAgent && (() => onLocateAgent(agent.id))}
                  onFind={() => onClearAgentOverride(agent.id)}
                  onSettings={isPiThere(agent) && onShowSection !== undefined ? () => onShowSection('pi') : undefined}
                />
              ))}
            </ul>
          )}
        </RowPlace>
        {agents !== null && statusError !== null && (
          <p data-settings-status-error role="alert" className="text-secondary text-warn">
            Couldn’t check programs. {statusError}
          </p>
        )}
      </Group>
      {shown !== null && <ProgramDetails agent={shown} remote={host.remote} name={host.name} onCopy={data.onCopy} />}
      {data.localModels !== undefined && (
        <Group name="local-models" title="Local models" untitled>
          {draw('localModels')}
        </Group>
      )}
      <Group name="shell" title={labelOf('terminalShell')} untitled close>
        {draw('terminalShell')}
      </Group>
    </HostedPage>
  )
}

const isFound = (agent: AgentSetup): boolean => agent.path !== null && agent.version !== null
/** Pi with a page of its own to open, whatever its version says. */
const isPiThere = (agent: AgentSetup): boolean => agent.id === 'pi' && agent.path !== null
/** Whether it is there and Floti cannot run it, such as a version too old for it. */
const isRefused = (agent: AgentSetup): boolean => isFound(agent) && agent.error !== null
const isUntested = (agent: AgentSetup): boolean =>
  isFound(agent) && !isRefused(agent) && agentHasTestedRange(agent) && !agent.tested

/** A program of the computer's: its name, how it was found, and what can be done about that. */
function ProgramRow({
  agent,
  selected,
  main,
  checking,
  onPick,
  onLocate,
  onFind,
  onSettings
}: {
  agent: AgentSetup
  selected: boolean
  /** Whether finding it is the one thing to do here. */
  main: boolean
  checking: boolean
  onPick: () => void
  /** Absent on another computer, whose files this PC's picker cannot browse. */
  onLocate: (() => void) | undefined
  onFind: () => void
  onSettings: (() => void) | undefined
}): JSX.Element {
  const missing = agent.path === null
  const warns = missing || agent.version === null || isRefused(agent) || isUntested(agent)
  const state = missing
    ? 'Not found'
    : agent.version === null
      ? 'Version unavailable'
      : agent.source === 'setting'
        ? 'Custom'
        : 'Found automatically'
  return (
    <li
      data-settings-agent={agent.id}
      className={cn(
        '-mx-2.5 flex min-h-[38px] flex-wrap items-center gap-x-2.5 rounded-raised px-2.5 transition-colors',
        selected ? 'bg-chosen' : 'hover:bg-fill-faint'
      )}
    >
      <button type="button" aria-pressed={selected} onClick={onPick} className="flex h-[38px] min-w-0 flex-1 items-center gap-2.5 text-left">
        <BackendIcon backend={agent.id} width={17} height={17} className="shrink-0" />
        <span data-settings-agent-name className="w-[137px] shrink-0 truncate text-body text-fg">
          {agent.name}
        </span>
        <span data-settings-agent-state className={cn('flex min-w-0 items-center gap-1.5 truncate text-body', warns ? 'text-warn' : 'text-fg-muted')}>
          {warns && <WarnIcon width={14} height={14} className="shrink-0" />}
          <span className="truncate">{state}</span>
        </span>
      </button>
      <span className="-mr-2 flex shrink-0 items-center">
        {onSettings !== undefined && (
          <Button kind="quiet" data-settings-open="pi" onClick={onSettings}>
            Pi settings
          </Button>
        )}
        {agent.source === 'setting' && (
          <Button kind="quiet" data-settings-clear-agent aria-label={`Find ${agent.name} automatically`} onClick={onFind}>
            Find automatically
          </Button>
        )}
        {onLocate !== undefined && (
          <Button
            kind={main ? 'main' : 'quiet'}
            size={main ? 'sm' : 'md'}
            className={main ? 'mr-2' : selected ? 'text-fg' : undefined}
            data-settings-locate
            aria-label={missing ? undefined : `Change ${agent.name}`}
            disabled={checking}
            onClick={onLocate}
          >
            {missing ? `Locate ${agent.name}` : 'Change'}
          </Button>
        )}
      </span>
    </li>
  )
}

/** The program picked: what it is, where, and what is wrong with it. */
function ProgramDetails({
  agent,
  remote,
  name,
  onCopy
}: {
  agent: AgentSetup
  remote: boolean
  name: string
  onCopy: (text: string) => Promise<boolean>
}): JSX.Element {
  const { path } = agent
  const [copied, copy] = useCopyFeedback(() => onCopy(path ?? ''))
  const facts: readonly [label: string, mark: `data-${string}`, value: string | null][] = [
    ['Version', 'data-settings-agent-version', agent.version],
    ['Program', 'data-settings-agent-path', path],
    ['Config folder', 'data-settings-agent-config', agent.configDir]
  ]
  return (
    <Group
      name="program-details"
      title={`${agent.name} details`}
      aside={
        path !== null && (
          <Button kind="quiet" className="-mr-2" data-settings-copy-path icon={<CopyIcon width={14} height={14} />} onClick={copy}>
            <span role="status">{copyPathLabel(copied)}</span>
          </Button>
        )
      }
    >
      <dl>
        {facts.map(([label, mark, value]) => (
          <Fact key={label} label={label}>
            <span {...{ [mark]: '' }} title={value ?? undefined}>
              {value ?? 'Unavailable'}
            </span>
          </Fact>
        ))}
        {agent.source === 'setting' && (
          <Fact label="Location">
            <span className="font-sans">Custom location</span>
          </Fact>
        )}
      </dl>
      {agent.error !== null && !isFound(agent) && <p className="text-secondary text-fg-muted">{agent.error}</p>}
      {remote && path === null && <p className="text-secondary text-fg-muted">Choose a file on {name} itself.</p>}
      {isRefused(agent) && (
        <p data-settings-version-refused className="mt-1.5 rounded-field bg-notice-warn px-3 py-2 text-secondary text-warn">
          {agent.error}
        </p>
      )}
      {isUntested(agent) && (
        <p data-settings-version-warning className="mt-1.5 rounded-field bg-notice-warn px-3 py-2 text-secondary text-warn">
          Some options may not work with this version. Tested versions {agent.testedRange.min}–{agent.testedRange.max}
        </p>
      )}
    </Group>
  )
}

/** More shells than this are a list rather than side by side. */
const SHELL_SEGMENTS_MOST = 3
const AUTOMATIC = ''
const OTHER = 'other'

/** The shell a terminal opens on the picked computer: found, one of those there, or another by its path. */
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
  const [typing, setTyping] = useState(false)
  const label = labelOf('terminalShell')
  if (unknown) {
    return (
      <Row label={label}>
        <UnknownValue />
      </Row>
    )
  }
  // One picked by hand may not be among those found, and is offered all the
  // same, or the row would show Automatic for a setting that is not.
  const found = shells.find((each) => shell !== null && sameFile(each.path, shell))
  const choices = [
    { id: AUTOMATIC, name: 'Automatic' },
    ...shells.map((each) => ({ id: each.path, name: each.label })),
    ...(shell !== null && found === undefined ? [{ id: shell, name: fileName(shell) }] : [])
  ]
  const chosen = shell === null ? AUTOMATIC : (found?.path ?? shell)
  const pick = (id: string): void => {
    if (id === OTHER) {
      setTyping(true)
      return
    }
    setTyping(false)
    if (id !== chosen) onChange(id === AUTOMATIC ? null : id)
  }
  return (
    <>
      <Row label={label} hint={hintOf('terminalShell')}>
        {choices.length <= SHELL_SEGMENTS_MOST ? (
          <Segmented
            label={label}
            mark="data-settings-terminal-shell"
            className="flex-wrap justify-end"
            options={[...choices, { id: OTHER, name: 'Other…' }]}
            chosen={typing ? OTHER : chosen}
            onChoose={pick}
          />
        ) : (
          <>
            <Select value={chosen} label={label} data-settings-terminal-shell={chosen} onChange={pick}>
              {choices.map((each) => (
                <option key={each.id} value={each.id}>
                  {each.name}
                </option>
              ))}
            </Select>
            <Button kind="quiet" className="-mr-2" aria-expanded={typing} data-settings-terminal-shell-other onClick={() => setTyping((now) => !now)}>
              Other…
            </Button>
          </>
        )}
      </Row>
      {typing && (
        <div className="flex items-start gap-2 pb-2">
          <div className="min-w-0 flex-1">
            <TypedPathField
              label="Shell path"
              placeholder="Full path to the shell"
              action="Use"
              mark="data-settings-terminal-shell"
              onPath={(path) =>
                onShellPath(path).then((refused) => {
                  if (refused === null) setTyping(false)
                  return refused
                })
              }
            />
          </div>
          {onLocate !== undefined && (
            <Button
              data-settings-terminal-shell-locate
              onClick={() => {
                setTyping(false)
                onLocate()
              }}
            >
              Browse
            </Button>
          )}
        </div>
      )}
    </>
  )
}

const sameFile = (a: string, b: string): boolean => a.toLowerCase() === b.toLowerCase()
const fileName = (path: string): string => path.split(/[\\/]/).pop() ?? path
