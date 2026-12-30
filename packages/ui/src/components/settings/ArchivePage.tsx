import type { JSX } from 'react'
import { formatBytes } from '../../lib/time'
import { Fact, Group, Row, Select, UnknownValue, Verdict } from '../SettingsKit'
import { isUnknown, type SettingsPaneProps } from './data'
import { HostedPage } from './HostedPage'
import { labelOf, hintOf, drawerOf, count, type SettingRow } from './rows'

/** A size as the archive is spoken of: `86 MB`, with no `.0`. */
export const archiveSize = (bytes: number): string => formatBytes(bytes).replace('.0 ', ' ')

export const ARCHIVE_ROWS: readonly SettingRow[] = [
  {
    id: 'transcriptArchiveMaxBytes',
    keys: ['transcriptArchiveMaxBytes'],
    page: 'archive',
    group: 'Session archive',
    label: labelOf('transcriptArchiveMaxBytes'),
    names: ['disk space', 'storage', 'history'],
    draw: (data) => {
      const { transcriptArchiveMaxBytes: maxBytes, onTranscriptArchiveMaxBytesChange: onMaxBytesChange } = data
      // A limit set outside the offered sizes is added to them, so the one in
      // force is always the one shown.
      const choices = ARCHIVE_LIMITS.includes(maxBytes) ? ARCHIVE_LIMITS : [maxBytes, ...ARCHIVE_LIMITS]
      return (
        <Row label={labelOf('transcriptArchiveMaxBytes')} hint={hintOf('transcriptArchiveMaxBytes')}>
          {isUnknown(data) ? (
            <UnknownValue />
          ) : (
            <Select
              value={String(maxBytes)}
              label={labelOf('transcriptArchiveMaxBytes')}
              data-settings-archive-max={String(maxBytes)}
              onChange={(value) => onMaxBytesChange(Number(value))}
            >
              {choices.map((bytes) => (
                <option key={bytes} value={String(bytes)}>
                  {archiveSize(bytes)}
                </option>
              ))}
            </Select>
          )}
        </Row>
      )
    }
  }
]

/**
 * Settings > Sessions > Session archive: how much the picked computer keeps of
 * ended sessions, and the one limit on it. The numbers are said, not drawn:
 * the archive grows a file of the user's.
 */
export function ArchivePage({ data }: { data: SettingsPaneProps }): JSX.Element {
  const { archiveStats, transcriptArchiveMaxBytes: maxBytes } = data
  const unknown = isUnknown(data)
  const stats = unknown ? null : archiveStats
  const used = stats?.storedBytes ?? 0
  const percent = maxBytes > 0 ? (used / maxBytes) * 100 : 0
  // Two significant figures below 1%, so what is stored never reads "0%".
  const percentText = percent === 0 ? '0%' : percent < 1 ? `${percent.toPrecision(2)}%` : `${percent.toFixed(1)}%`
  const draw = drawerOf(ARCHIVE_ROWS, data)
  return (
    <HostedPage data={data} section="archive">
      <Group name="archive" title="Session archive" untitled hint="Floti keeps a copy even if the program deletes its conversation.">
        <div className="py-1.5">
          <Verdict
            data-settings-archive-state={unknown ? 'unknown' : stats === null ? 'reading' : stats.sessions === 0 ? 'empty' : 'holding'}
            tone={stats === null ? 'todo' : 'ok'}
            text={
              unknown
                ? 'Unknown'
                : stats === null
                  ? 'Loading…'
                  : stats.sessions === 0
                    ? 'No saved conversations'
                    : count(stats.sessions, 'conversation')
            }
          />
          {stats !== null && (
            <dl className="mt-1.5">
              <Fact label="Sessions">
                <span data-settings-archive-sessions={String(stats.sessions)}>{stats.sessions.toLocaleString()}</span>
              </Fact>
              <Fact label="Messages">{stats.messages.toLocaleString()}</Fact>
              <Fact label="Space used">
                <span data-settings-archive-stored={String(used)}>
                  {archiveSize(used)} of {archiveSize(maxBytes)} ({percentText})
                </span>
              </Fact>
              <Fact label="Sessions removed">
                <span data-settings-archive-evicted={String(stats.evictedSessions)}>{stats.evictedSessions.toLocaleString()}</span>
              </Fact>
            </dl>
          )}
        </div>
        {draw('transcriptArchiveMaxBytes')}
      </Group>
    </HostedPage>
  )
}

const MB = 1024 ** 2
const GB = 1024 ** 3
/** The limits offered. Another, down to a kilobyte, is taken from a check or an agent. */
const ARCHIVE_LIMITS: readonly number[] = [256 * MB, 512 * MB, GB, 2 * GB, 4 * GB, 8 * GB]
