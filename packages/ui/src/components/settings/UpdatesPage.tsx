import type { JSX } from 'react'
import { cn } from '../../lib/cn'
import { formatAge } from '../../lib/time'
import { Button } from '../Button'
import { RefreshIcon } from '../icons'
import { Actions, Fact, Group, RowPlace, Verdict } from '../SettingsKit'
import { hostOf, isUnknown, type SettingsPaneProps, type UpdateView } from './data'
import { HostedPage } from './HostedPage'
import { drawerOf, hintOf, labelOf, SwitchRow, type SettingRow } from './rows'

export const UPDATES_ROWS: readonly SettingRow[] = [
  {
    id: 'updateCheck',
    keys: ['updateCheck'],
    page: 'updates',
    group: 'Updates',
    label: labelOf('updateCheck'),
    names: ['Update automatically', 'automatic updates'],
    draw: (data) => (
      <SwitchRow
        label={labelOf('updateCheck')}
        hint={hintOf('updateCheck')}
        mark="data-settings-update-check"
        on={data.updateCheck}
        unknown={isUnknown(data)}
        onChange={data.onUpdateCheckChange}
      />
    )
  },
  {
    id: 'version',
    keys: [],
    page: 'updates',
    group: 'Updates',
    label: 'Check for updates',
    names: ['version', 'release notes', 'update now', 'install update'],
    // Another computer's floti is updated from its row in Computers & phones.
    shown: (data) => !hostOf(data).remote,
    value: ({ appVersion }) => appVersion
  }
]

/**
 * Settings > Updates: what this build is, what the newest one is, and the two
 * things a person may ask this PC's host: check now, and update.
 *
 * Check now is live whatever the switch says, which governs only whether the
 * host asks by itself, and Release notes whatever the last check found.
 * Update is offered only while a newer release exists and the host updates;
 * the desktop closes when the update is ready for it and is opened again by
 * it, its sessions running throughout.
 *
 * Another computer shows only its own switch: its floti is updated from
 * Computers & phones, which says where its version stands.
 */
export function UpdatesPage({ data }: { data: SettingsPaneProps }): JSX.Element {
  const { appVersion, releasesUrl, updateError, updateChecking: checking, onCheckForUpdate, onInstallUpdate, onOpenReleases, onShowSection } = data
  const host = hostOf(data)
  // An update it is running says how it goes while it restarts. Anything else it said is not known to hold.
  const isLost = isUnknown(data) && (data.update === null || data.update.installing === null)
  const update = isLost ? null : data.update
  const outcome: UpdateOutcome = isLost ? { state: 'unheard', tone: 'todo', text: 'Unknown' } : updateOutcome(update, checking, updateError)
  const updates = update !== null && update.unavailable === null
  const installing = update !== null && update.installing !== null
  const automatic = drawerOf(UPDATES_ROWS, data)('updateCheck')

  if (host.remote) {
    return (
      <HostedPage data={data} section="updates">
        <Group name="updates" title="Updates" untitled>
          {automatic}
          <p data-settings-update-elsewhere className="mt-1.5 text-body text-fg-muted">
            Update {host.name} in{' '}
            <button type="button" onClick={() => onShowSection?.('computers')} className="text-accent-text hover:underline">
              Computers & phones
            </button>
            .
          </p>
        </Group>
      </HostedPage>
    )
  }

  return (
    <HostedPage data={data} section="updates">
      <Group name="updates" title="Updates" untitled>
        <RowPlace id="version">
          <Verdict data-settings-update-outcome={outcome.state} tone={outcome.tone} text={outcome.text} />
        </RowPlace>
        <dl className="mt-1.5">
          <Fact label="Installed version">
            <span data-settings-app-version>{appVersion ?? 'Unknown'}</span>
          </Fact>
          {/* What the last check that read the release list found, kept across one that could not. */}
          <Fact label="Latest version">
            <span data-settings-latest-version>{update?.newest ?? 'Unknown'}</span>
          </Fact>
          {outcome.state === 'current' && update !== null && (
            <Fact label="Last checked">
              <span data-settings-update-checked className="font-sans">
                {checkedWhen(update.checkedAt)}
              </span>
            </Fact>
          )}
        </dl>
        {automatic}
        <Actions>
          {update?.newer === true && updates && (
            <Button kind="main" data-settings-update-install disabled={installing} title="Floti closes during the update." onClick={onInstallUpdate}>
              Update to {update.newest}
            </Button>
          )}
          <Button
            data-settings-update-now
            disabled={checking || installing || !updates}
            icon={<RefreshIcon width={14} height={14} className={cn(checking && 'animate-spin')} />}
            onClick={onCheckForUpdate}
          >
            Check now
          </Button>
          <Button kind="quiet" data-settings-releases disabled={releasesUrl === null} title={releasesUrl ?? 'Release notes unavailable'} onClick={onOpenReleases}>
            Release notes
          </Button>
        </Actions>
        {update?.newer === true && updates && <p className="mt-1.5 text-secondary text-fg-muted">Floti closes during the update.</p>}
      </Group>
    </HostedPage>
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
      ? { state: 'unheard', tone: 'todo', text: 'Connecting to this PC…' }
      : { state: 'unheard', tone: 'todo', text: `Couldn’t connect to this PC. ${error}` }
  }
  if (update.unavailable === 'readOnly') {
    return {
      state: 'unavailable',
      tone: 'todo',
      text: 'Development builds skip update checks.'
    }
  }
  if (update.unavailable === 'notStandalone') {
    return {
      state: 'unavailable',
      tone: 'todo',
      text: 'This installation can’t update automatically.'
    }
  }
  if (update.installing !== null) return { state: 'installing', tone: 'todo', text: update.installing.line }
  if (checking) return { state: 'checking', tone: 'todo', text: 'Checking for updates…' }
  if (update.installFailed !== null) {
    return { state: 'installFailed', tone: 'warn', text: `Update failed. ${update.installFailed}` }
  }
  if (error !== null) return { state: 'unreachable', tone: 'todo', text: `Couldn’t connect to this PC. ${error}` }
  if (update.failed !== null) {
    return { state: 'unreachable', tone: 'todo', text: `Couldn’t check for updates. ${update.failed}` }
  }
  if (update.newest === null) {
    return { state: 'unasked', tone: 'todo', text: 'No checks yet' }
  }
  if (update.newer) {
    return {
      state: 'newer',
      tone: 'todo',
      text: `${update.newest} available`
    }
  }
  return {
    state: 'current',
    tone: 'ok',
    text: 'Up to date'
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
