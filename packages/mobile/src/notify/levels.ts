import type { HostSettings, NotifyLevel } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'

/** What each level is called, as on the desktop (`NOTIFY_LEVEL_LABELS`). */
export const LEVEL_NAMES: Readonly<Record<NotifyLevel, string>> = {
  every: 'Every response',
  needsMe: 'Only when it needs me',
  off: 'Off'
}

const LEVELS: readonly NotifyLevel[] = ['every', 'needsMe', 'off']

interface LevelOption {
  readonly value: NotifyLevel
  readonly name: string
  readonly detail?: string
  readonly off: boolean
}

/** The levels to choose from, with the default marked where there is one. */
export function levelsOf(defaultLevel: NotifyLevel | null, off: boolean): LevelOption[] {
  return LEVELS.map((value) => ({
    value,
    name: LEVEL_NAMES[value],
    ...(value === defaultLevel && { detail: 'Default' }),
    off
  }))
}

/** What a host tells phones where nothing else was chosen. */
export interface HostLevels {
  readonly level: NotifyLevel
  /** Also while Floti was last used on a computer. */
  readonly fromComputer: boolean
}

/** Null for a host that has no levels: an older one sends neither setting. */
export function hostLevels(settings: Partial<HostSettings>): HostLevels | null {
  const { notifyDefault, notifyFromComputer } = settings
  return notifyDefault === undefined ? null : { level: notifyDefault, fromComputer: notifyFromComputer === true }
}
