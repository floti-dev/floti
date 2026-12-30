import type { JSX } from 'react'
import { formatBytes } from '../../lib/time'
import { Divider, Fact, Group, Row, Select, UnknownValue, Verdict } from '../SettingsKit'
import { isUnknown, type SettingsPaneProps } from './data'
import { labelOf, hintOf, NOTHING, count, drawerOf, type SettingRow } from './rows'

export const ARCHIVE_ROWS: readonly SettingRow[] = [
  {
    id: 'transcriptArchiveMaxBytes',
    keys: ['transcriptArchiveMaxBytes'],
    page: 'archive',
    group: 'Transcript archive',
    label: labelOf('transcriptArchiveMaxBytes'),
    draw: (data) => {
      const { transcriptArchiveMaxBytes: maxBytes, onTranscriptArchiveMaxBytesChange: onMaxBytesChange } = data
      // A ceiling set outside the offered list - by a check, or by a build that
      // offered different sizes - is added to the list rather than silently
      // replaced by the nearest one, which would make the select lie about what is
      // in force the moment it painted.
      const choices = ARCHIVE_CEILINGS.some((choice) => choice.bytes === maxBytes)
        ? ARCHIVE_CEILINGS
        : [{ bytes: maxBytes, label: formatBytes(maxBytes) }, ...ARCHIVE_CEILINGS]
      return (
        <Row label={labelOf('transcriptArchiveMaxBytes')} hint={hintOf('transcriptArchiveMaxBytes')}>
          {isUnknown(data) ? (
            <UnknownValue />
          ) : (
            <Select
              value={String(maxBytes)}
              label="How much of the database the archive may use"
              data-settings-archive-max={String(maxBytes)}
              onChange={(value) => onMaxBytesChange(Number(value))}
            >
              {choices.map((choice) => (
                <option key={choice.bytes} value={String(choice.bytes)}>
                  {choice.label}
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
 * What Floti has kept, and the one knob over it.
 *
 * The figures are stated rather than drawn. A bar with no number on it would
 * be exactly the wrong answer here: the whole reason this group exists is that
 * `desktop.db` is the user's file and a feature that grows it silently is one they
 * find out about from their disk. So the sentence says how many conversations,
 * how many messages, how many bytes, and how many bytes out of how many - and,
 * when the ceiling has actually bitten, how many conversations it dropped.
 *
 * There is no on/off switch and that is deliberate; the field's comment in
 * `types.ts` has the argument. What can be turned down is the ceiling.
 */
export function ArchivePage({ data }: { data: SettingsPaneProps }): JSX.Element {
  const { archiveStats: read, transcriptArchiveMaxBytes: maxBytes } = data
  const unknown = isUnknown(data)
  const stats = unknown ? null : read
  const used = stats?.storedBytes ?? 0
  const percent = maxBytes > 0 ? (used / maxBytes) * 100 : 0
  // Two significant figures below 1%, so a real archive on a default ceiling
  // reads "0.00014%" rather than "0%" - which would say "nothing is stored"
  // about something that is.
  const percentText = percent === 0 ? '0%' : percent < 1 ? `${percent.toPrecision(2)}%` : `${percent.toFixed(1)}%`
  const draw = drawerOf(ARCHIVE_ROWS, data)
  return (
    <Group
      name="archive"
      title="Transcript archive"
      hint="Copies of conversations, kept after a program deletes its own."
    >
      <div className="pb-1">
        <Verdict
          data-settings-archive-state={
            unknown ? 'unknown' : stats === null ? 'reading' : stats.sessions === 0 ? 'empty' : 'holding'
          }
          tone={stats === null ? 'todo' : 'ok'}
          text={
            unknown
              ? 'Unknown'
              : stats === null
                ? 'Reading…'
                : stats.sessions === 0
                  ? 'Nothing archived yet'
                  : `${count(stats.sessions, 'conversation')} kept`
          }
        />
        <dl className="mt-2.5 space-y-1.5">
          <Fact label="Kept">
            <span data-settings-archive-sessions={String(stats?.sessions ?? 0)}>
              {unknown
                ? NOTHING
                : `${count(stats?.sessions ?? 0, 'session')} · ${count(stats?.messages ?? 0, 'message')}`}
            </span>
          </Fact>
          <Fact label="Stored">
            <span data-settings-archive-stored={String(used)}>
              {unknown ? NOTHING : `${formatBytes(used)} of ${formatBytes(maxBytes)} (${percentText})`}
            </span>
          </Fact>
          <Fact label="Removed">
            <span data-settings-archive-evicted={String(stats?.evictedSessions ?? 0)}>
              {unknown ? NOTHING : count(stats?.evictedSessions ?? 0, 'session')}
            </span>
          </Fact>
        </dl>
      </div>

      <Divider />

      {draw('transcriptArchiveMaxBytes')}
    </Group>
  )
}

/**
 * The ceilings this pane offers.
 *
 * Not the validator's range, which runs from a kilobyte so that a check can
 * drive eviction. These are the sizes a person would choose, and the smallest
 * of them is still four hundred times the whole archive on the machine this was
 * written against (1.47 MB for 21,952 messages out of 311 MB of transcripts).
 */
const ARCHIVE_CEILINGS = [
  { bytes: 256 * 1024 * 1024, label: '256 MB' },
  { bytes: 512 * 1024 * 1024, label: '512 MB' },
  { bytes: 1024 ** 3, label: '1 GB' },
  { bytes: 2 * 1024 ** 3, label: '2 GB' },
  { bytes: 4 * 1024 ** 3, label: '4 GB' },
  { bytes: 8 * 1024 ** 3, label: '8 GB' }
] as const
