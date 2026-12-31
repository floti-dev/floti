import { useId, type ComponentType, type JSX, type SVGProps } from 'react'
import { cn } from '../lib/cn'
import { ROW_SELECTED } from '../lib/rows'
import {
  AgentIcon,
  CommandIcon,
  GlobeIcon,
  HistoryIcon,
  KeyboardIcon,
  KeyIcon,
  LayersIcon,
  MicIcon,
  MonitorIcon,
  PlugIcon,
  RefreshIcon,
  ShareIcon,
  SlidersIcon,
  SunIcon,
  TerminalIcon,
  WorkspaceIcon
} from './icons'

/**
 * Settings' pages: the twelve the sidebar lists, in three groups, and the
 * inner ones, each opened from its parent and leading back to it.
 */
export type SettingsSectionId =
  | 'appearance'
  | 'keyboard'
  /** Speech dictation, where this computer runs it. */
  | 'speech'
  | 'terminal'
  | 'browser'
  | 'sessions'
  /** What is kept of ended sessions, in Sessions. */
  | 'archive'
  | 'agents'
  /** What a computer's sessions may do, in Agents. */
  | 'permissions'
  | 'programs'
  /** Pi's own configuration, in Programs. */
  | 'pi'
  /** The models a computer runs itself, in Programs. */
  | 'local-models'
  | 'workspace'
  | 'plugins'
  /** What plugins sign in with, in Plugins. */
  | 'secrets'
  | 'computers'
  /** Web pages shared from a computer, in Computers & phones. */
  | 'sharing'
  | 'updates'
  /** One plugin's page, by its folder: a plugin whose manifest failed has no id. */
  | `plugin:${string}`

export type SettingsGroup = 'preferences' | 'work' | 'system'

export interface SettingsSection {
  id: SettingsSectionId
  label: string
  /** The names its settings were under before, which the search finds it by. */
  names?: readonly string[]
  group: SettingsGroup
  icon: ComponentType<SVGProps<SVGSVGElement>>
  /** The page it is opened from and leads back to. The sidebar lists none that has one. */
  under?: SettingsSectionId
  /** Its values are kept by a computer, so it has the computer picker. */
  hosted?: boolean
}

/** In the order the sidebar lists them, each inner page after its parent. */
export const SETTINGS_SECTIONS: readonly SettingsSection[] = [
  { id: 'appearance', label: 'Appearance', group: 'preferences', icon: SunIcon },
  { id: 'keyboard', label: 'Keyboard', names: ['General'], group: 'preferences', icon: KeyboardIcon },
  { id: 'speech', label: 'Speech dictation', group: 'preferences', icon: MicIcon },
  { id: 'terminal', label: 'Terminal', group: 'preferences', icon: TerminalIcon },
  { id: 'browser', label: 'Browser & files', names: ['Files'], group: 'preferences', icon: GlobeIcon },
  { id: 'sessions', label: 'Sessions', group: 'work', icon: LayersIcon, hosted: true },
  { id: 'archive', label: 'Session archive', names: ['Archive'], group: 'work', icon: HistoryIcon, under: 'sessions', hosted: true },
  { id: 'agents', label: 'Agents', group: 'work', icon: AgentIcon, hosted: true },
  { id: 'permissions', label: 'Session permissions', names: ['Tools'], group: 'work', icon: SlidersIcon, under: 'agents', hosted: true },
  { id: 'programs', label: 'Programs', group: 'work', icon: CommandIcon, hosted: true },
  { id: 'pi', label: 'Pi settings', group: 'work', icon: CommandIcon, under: 'programs', hosted: true },
  { id: 'local-models', label: 'Local models', group: 'work', icon: CommandIcon, under: 'programs', hosted: true },
  { id: 'workspace', label: 'Workspace', group: 'work', icon: WorkspaceIcon, hosted: true },
  { id: 'plugins', label: 'Plugins', group: 'work', icon: PlugIcon, hosted: true },
  { id: 'secrets', label: 'Secrets', group: 'work', icon: KeyIcon, under: 'plugins', hosted: true },
  // Its rows are the computers, and the one picked is the picker's.
  { id: 'computers', label: 'Computers & phones', names: ['Hosts', 'Devices'], group: 'system', icon: MonitorIcon },
  { id: 'sharing', label: 'Web sharing', group: 'system', icon: ShareIcon, under: 'computers', hosted: true },
  { id: 'updates', label: 'Updates', group: 'system', icon: RefreshIcon, hosted: true }
]

/**
 * The ids pages had before, each with the page its settings are on now: what
 * an older host, a link or an agent's `desktop_open` may still name.
 */
const FORMER_SECTIONS: Readonly<Record<string, SettingsSectionId>> = {
  general: 'keyboard',
  files: 'browser',
  tools: 'permissions',
  hosts: 'computers',
  devices: 'computers'
}

/** The page `id` names, by the id it has or one it had; null when it names none. */
export function settingsSectionNamed(id: string): SettingsSectionId | null {
  return SETTINGS_SECTIONS.find((section) => section.id === id)?.id ?? (Object.hasOwn(FORMER_SECTIONS, id) ? FORMER_SECTIONS[id]! : null)
}

export const pluginSection = (path: string): SettingsSectionId => `plugin:${path}`

/** What is known of page `id`; a plugin's own is in Plugins. */
export function settingsSection(id: SettingsSectionId): SettingsSection {
  if (id.startsWith('plugin:')) return { id, label: 'Plugin', group: 'work', icon: PlugIcon, under: 'plugins', hosted: true }
  return SETTINGS_SECTIONS.find((section) => section.id === id) ?? SETTINGS_SECTIONS[0]!
}

/** The page of the sidebar that `id` is in: itself, or the one it is opened from. */
export const settingsPageOf = (id: SettingsSectionId): SettingsSectionId => settingsSection(id).under ?? id

const GROUPS: readonly { id: SettingsGroup; label: string }[] = [
  { id: 'preferences', label: 'Preferences' },
  { id: 'work', label: 'Work' },
  { id: 'system', label: 'System' }
]

export interface SettingsSectionsProps {
  current: SettingsSectionId
  onSelect: (id: SettingsSectionId) => void
  /** Whether this computer runs Speech dictation, whose page is then listed. */
  speech?: boolean | undefined
  /** While Settings is searched: how many results each page has, its inner pages' among them. */
  found?: ReadonlyMap<SettingsSectionId, number> | undefined
}

/** The list of pages, in its groups. The page an inner one is opened from is the lit one. */
export function SettingsSections({ current, onSelect, speech = false, found }: SettingsSectionsProps): JSX.Element {
  const ids = useId()
  // While it is searched the page on show is the results, which are none of these.
  const lit = found === undefined ? settingsPageOf(current) : null
  return (
    <nav aria-label="Settings sections" className="flex flex-col px-2 pt-0.5 pb-2">
      {GROUPS.map((group) => (
        <div key={group.id} role="group" aria-labelledby={`${ids}-${group.id}`} data-settings-group-list={group.id} className="contents">
          <span id={`${ids}-${group.id}`} className="flex h-[30px] shrink-0 items-center px-2.5 pt-1 text-body text-fg-muted">
            {group.label}
          </span>
          {SETTINGS_SECTIONS.filter(
            (section) => section.group === group.id && section.under === undefined && (section.id !== 'speech' || speech || current === 'speech')
          ).map(({ id, label, icon: Icon }) => (
            <button
              key={id}
              type="button"
              data-settings-section-link={id}
              aria-current={id === lit ? 'page' : undefined}
              aria-label={found?.has(id) === true ? `${label} ${String(found.get(id))}` : undefined}
              onClick={() => onSelect(id)}
              className={cn(
                'flex h-7 w-full shrink-0 items-center gap-2.5 rounded-raised px-2.5 text-left text-body transition-colors',
                id === lit
                  ? cn(ROW_SELECTED, 'text-fg')
                  : cn('hover:bg-fill-faint hover:text-fg active:bg-fill', found === undefined ? 'text-fg-muted' : found.has(id) ? 'text-fg' : 'text-off')
              )}
            >
              <Icon width={15} height={15} className={cn('shrink-0', id !== lit && found === undefined && 'text-fg-subtle')} />
              <span className="min-w-0 flex-1 truncate">{label}</span>
              {found?.has(id) === true && (
                <span data-settings-section-found className="-mr-1.5 -ml-1.5 shrink-0 text-fg-muted tabular-nums">
                  {found.get(id)}
                </span>
              )}
            </button>
          ))}
        </div>
      ))}
    </nav>
  )
}
