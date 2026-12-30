import type { JSX } from 'react'
import { Group, Row } from '../SettingsKit'
import { Switch } from '../Switch'
import type { SettingsPaneProps } from './data'
import { labelOf, hintOf, drawerOf, type SettingRow } from './rows'

export const FILES_ROWS: readonly SettingRow[] = [
  {
    id: 'filesWrap',
    keys: ['filesWrap'],
    page: 'files',
    group: 'Files',
    label: labelOf('filesWrap'),
    draw: ({ filesWrap: wrap, onFilesWrapChange: onWrapChange }) => (
      <Row label={labelOf('filesWrap')} hint={hintOf('filesWrap')}>
        <span data-settings-files-wrap={String(wrap)}>
          <Switch on={wrap} onChange={onWrapChange} label="Wrap long lines in files" />
        </span>
      </Row>
    )
  }
]

/** Settings > Files: whether a long line wraps, which the toggle in a file’s own status line writes too. */
export function FilesPage({ data }: { data: SettingsPaneProps }): JSX.Element {
  const draw = drawerOf(FILES_ROWS, data)
  return (
    <Group name="files" title="Files">
      {draw('filesWrap')}
    </Group>
  )
}
