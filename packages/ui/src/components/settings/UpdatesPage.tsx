import type { JSX } from 'react'
import { cn } from '../../lib/cn'
import { formatAge } from '../../lib/time'
import { Action, Actions, Divider, Fact, Group, Row, UnknownValue, Verdict } from '../SettingsKit'
import { Switch } from '../Switch'
import { RefreshIcon } from '../icons'
import { isUnknown, THIS_PC, type UpdateView, type SettingsPaneProps } from './data'
import { labelOf, hintOf, NOTHING, drawerOf, type SettingRow } from './rows'

export const UPDATES_ROWS: readonly SettingRow[] = [
  {
    id: 'updateCheck',
    keys: ['updateCheck'],
    page: 'updates',
    group: 'Updates',
    label: labelOf('updateCheck'),
    draw: (data) => (
      <Row label={labelOf('updateCheck')} hint={hintOf('updateCheck')}>
        {isUnknown(data) ? (
          <UnknownValue />
        ) : (
          <span data-settings-update-check={String(data.updateCheck)}>
            <Switch
              on={data.updateCheck}
              onChange={data.onUpdateCheckChange}
              label="Look for a newer floti once a day and install it"
            />
          </span>
        )}
      </Row>
    )
  }
]

/**
 * Releases: what this build is, what the newest one is, and the two things a
 * person may ask this PC's host: check now, and update.
 *
 * Check now is live whatever the tick says - the setting governs whether the
 * host asks by itself, not whether the user may - and Release notes is live
 * whatever the last check found, because "up to date", "could not check" and
 * "never checked" are the states in which somebody wants to look for
 * themselves. Update is offered only while a newer release exists and the
 * host updates; the desktop closes when the update is ready for it and the update
 * opens it again, its sessions running throughout. On a host that does not
 * update, the sentence says why and both buttons that would ask it rest.
 *
 * A host on another computer shows only its own tick: its floti is checked
 * and updated from Settings › Hosts, which says where its version stands.
 */
export function UpdatesPage({ data }: { data: SettingsPaneProps }): JSX.Element {
  const {
    host = THIS_PC,
    appVersion,
    releasesUrl,
    update,
    updateError: error,
    updateChecking: checking,
    onCheckForUpdate: onCheckNow,
    onInstallUpdate: onInstall,
    onOpenReleases,
    onShowSection
  } = data
  const onShowHosts = onShowSection === undefined ? undefined : () => onShowSection('hosts')
  const outcome = updateOutcome(update, checking, error)
  const updates = update !== null && update.unavailable === null
  const installing = update !== null && update.installing !== null
  const tick = drawerOf(UPDATES_ROWS, data)('updateCheck')

  if (host.remote) {
    return (
      <Group name="updates" title="Updates">
        {tick}
        <p data-settings-update-elsewhere className="mt-2 text-secondary text-fg-muted">
          Update {host.name} in{' '}
          {onShowHosts === undefined ? (
            'Settings › Hosts'
          ) : (
            <button type="button" onClick={onShowHosts} className="text-accent-text hover:underline">
              Settings › Hosts
            </button>
          )}
          .
        </p>
      </Group>
    )
  }

  return (
    <Group name="updates" title="Updates">
      <div className="pb-1">
        <Verdict data-settings-update-outcome={outcome.state} tone={outcome.tone} text={outcome.text} />
        <dl className="mt-2.5 space-y-1.5">
          <Fact label="Version">
            <span data-settings-app-version>{appVersion ?? NOTHING}</span>
          </Fact>
          {/* What the host's last check that read the release list found,
              kept across a check that could not: the release did not stop
              existing because the network went away. */}
          <Fact label="Latest">
            <span data-settings-latest-version>{update?.newest ?? NOTHING}</span>
          </Fact>
        </dl>
      </div>

      <Divider />

      {tick}

      <Actions>
        {update?.newer === true && updates && (
          <Action
            data-settings-update-install
            primary
            onClick={onInstall}
            disabled={installing}
            title="Floti closes to update."
          >
            Update to {update.newest}
          </Action>
        )}
        {/* Disabled while a check is in flight, while an update runs and on
            a host that does not update - never because the tick above is
            off. */}
        <Action data-settings-update-now onClick={onCheckNow} disabled={checking || installing || !updates}>
          <RefreshIcon className={cn(checking && 'animate-spin')} />
          Check now
        </Action>
        <Action
          data-settings-releases
          onClick={onOpenReleases}
          disabled={releasesUrl === null}
          title={releasesUrl ?? 'Release notes link unavailable'}
        >
          Release notes
        </Action>
      </Actions>
    </Group>
  )
}

/** The things this group can be saying, named so a driver can read one. */
export type UpdateOutcomeState =
  | 'unheard'
  | 'unavailable'
  | 'installing'
  | 'checking'
  | 'installFailed'
  | 'unreachable'
  | 'unasked'
  | 'newer'
  | 'current'

export interface UpdateOutcome {
  state: UpdateOutcomeState
  tone: 'ok' | 'warn' | 'todo'
  text: string
}

/**
 * The whole of what this group says, as one pure function of what it was given.
 *
 * Separate from the component because the states are the interesting part
 * and a component cannot be asked what it would say. Exported so a driver could
 * reach it - though a check should write its own expected sentences rather than
 * import these, because one that asked this function what this function says
 * would be asserting that the code agrees with itself.
 *
 * A host that does not update comes first: it is why nothing else here can
 * happen, and a dev run says so rather than showing an error. A check that
 * could not reach the release is `todo` and not `warn`: offline is an
 * expected answer, and a warning triangle would blame the user's network for
 * a request the host made on its own. An update that failed is `warn`: it
 * was asked for and did not happen.
 */
export function updateOutcome(
  update: UpdateView | null,
  checking: boolean,
  error: string | null = null
): UpdateOutcome {
  if (update === null) {
    return error === null
      ? { state: 'unheard', tone: 'todo', text: 'Waiting for this PC’s host.' }
      : { state: 'unheard', tone: 'todo', text: `Could not reach this PC’s host: ${error}.` }
  }
  if (update.unavailable === 'readOnly') {
    return {
      state: 'unavailable',
      tone: 'todo',
      text: 'Update checks are turned off in development builds.'
    }
  }
  if (update.unavailable === 'notStandalone') {
    return {
      state: 'unavailable',
      tone: 'todo',
      text: "Automatic updates are unavailable for this installation."
    }
  }
  if (update.installing !== null) return { state: 'installing', tone: 'todo', text: update.installing.line }
  if (checking) return { state: 'checking', tone: 'todo', text: 'Checking for updates…' }
  if (update.installFailed !== null) {
    return { state: 'installFailed', tone: 'warn', text: `The update did not finish: ${update.installFailed}` }
  }
  if (error !== null) return { state: 'unreachable', tone: 'todo', text: `Could not reach this PC’s host: ${error}.` }
  if (update.failed !== null) {
    return { state: 'unreachable', tone: 'todo', text: `Could not check for updates: ${update.failed}` }
  }
  if (update.newest === null) {
    return { state: 'unasked', tone: 'todo', text: 'Not checked yet.' }
  }
  if (update.newer) {
    return {
      state: 'newer',
      tone: 'todo',
      text: `${update.newest} is available.`
    }
  }
  return {
    state: 'current',
    tone: 'ok',
    text: `Up to date. Checked ${checkedWhen(update.checkedAt)}.`
  }
}

/**
 * "just now" or "5m ago", from the instant the check carries.
 *
 * `formatAge` answers `now` under a minute, which does not take the word "ago",
 * and an unparseable instant answers nothing at all rather than `NaNm` - a row
 * or a payload from another build is a fact about the past, and the sentence
 * around this one is still true without its last clause.
 */
function checkedWhen(checkedAt: string | null): string {
  if (checkedAt === null) return 'this session'
  const at = Date.parse(checkedAt)
  if (!Number.isFinite(at)) return 'this session'
  const age = formatAge(at)
  return age === 'now' ? 'just now' : `${age} ago`
}
