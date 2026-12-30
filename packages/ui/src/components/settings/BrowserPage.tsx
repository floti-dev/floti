import type { JSX } from 'react'
import { browserSearchName, BROWSER_SEARCH_ENGINES, type BrowserReach } from '@floti/core/types'
import { Button } from '../Button'
import { SlidersIcon } from '../icons'
import { Segmented } from '../Segmented'
import { Group, Row, SettingsPage } from '../SettingsKit'
import type { SettingsPaneProps } from './data'
import { labelOf, hintOf, drawerOf, SwitchRow, type SettingRow } from './rows'

const REACHES: readonly { id: BrowserReach; name: string }[] = [
  { id: 'web', name: 'All sites' },
  { id: 'local', name: 'Localhost only' }
]

export const BROWSER_ROWS: readonly SettingRow[] = [
  {
    id: 'browserReach',
    keys: ['browserReach'],
    page: 'browser',
    group: 'Browser',
    label: labelOf('browserReach'),
    names: ['Allowed sites', 'web access', 'localhost'],
    draw: ({ browserReach, onBrowserReachChange }) => (
      <Row label={labelOf('browserReach')} hint={hintOf('browserReach', browserReach)}>
        <Segmented
          label={labelOf('browserReach')}
          mark="data-settings-browser-reach"
          options={REACHES}
          chosen={browserReach}
          onChoose={onBrowserReachChange}
        />
      </Row>
    )
  },
  {
    id: 'browserSearch',
    keys: ['browserSearch'],
    page: 'browser',
    group: 'Browser',
    label: labelOf('browserSearch'),
    names: ['Search from the address bar', 'search engine'],
    draw: ({ browserSearch, onBrowserSearchChange }) => (
      <Row label={labelOf('browserSearch')} hint={hintOf('browserSearch', browserSearch)}>
        <Segmented
          label={labelOf('browserSearch')}
          mark="data-settings-browser-search"
          options={BROWSER_SEARCH_ENGINES.map((id) => ({ id, name: browserSearchName(id) ?? 'Off' }))}
          chosen={browserSearch}
          onChoose={onBrowserSearchChange}
        />
      </Row>
    )
  },
  {
    id: 'browserMcpLocalOnly',
    keys: ['browserMcpLocalOnly'],
    page: 'browser',
    group: 'Browser',
    label: labelOf('browserMcpLocalOnly'),
    names: ['agents', 'local sites'],
    // Never disabled where a computer's browser tools are off: it is a
    // standing preference, and is found as it was left when they are on again.
    draw: ({ browserMcpLocalOnly, onBrowserMcpLocalOnlyChange }) => (
      <SwitchRow
        label={labelOf('browserMcpLocalOnly')}
        hint={hintOf('browserMcpLocalOnly')}
        mark="data-settings-browser-mcp-local"
        on={browserMcpLocalOnly}
        onChange={onBrowserMcpLocalOnlyChange}
      />
    )
  },
  {
    id: 'filesWrap',
    keys: ['filesWrap'],
    page: 'browser',
    group: 'Files',
    label: labelOf('filesWrap'),
    names: ['Wrap long lines in files', 'word wrap', 'line wrap'],
    draw: ({ filesWrap, onFilesWrapChange }) => (
      <SwitchRow label={labelOf('filesWrap')} hint={hintOf('filesWrap')} mark="data-settings-files-wrap" on={filesWrap} onChange={onFilesWrapChange} />
    )
  }
]

/**
 * Settings > Browser & files, as this desktop keeps them: where the browser
 * may go, what its address bar does with a phrase, whether sessions' browser
 * tools are held to localhost when the browser is not, and how a file is
 * drawn. Whether a computer's sessions have the browser tools at all is that
 * computer's, in Session permissions.
 *
 * What else the browser refuses (downloads, permissions, certificates) is no
 * setting: it is the app's posture.
 */
export function BrowserPage({ data }: { data: SettingsPaneProps }): JSX.Element {
  const { onShowSection } = data
  const draw = drawerOf(BROWSER_ROWS, data)
  return (
    <SettingsPage section="browser">
      <Group name="browser" title="Browser" hint="Downloads open in your default browser.">
        {draw('browserReach')}
        {draw('browserSearch')}
        {draw('browserMcpLocalOnly')}
        {onShowSection !== undefined && (
          <Button
            kind="quiet"
            size="sm"
            className="-ml-2"
            data-settings-browser-tools-pointer
            icon={<SlidersIcon width={14} height={14} />}
            onClick={() => onShowSection('permissions')}
          >
            Session permissions
          </Button>
        )}
      </Group>
      <Group name="files" title="Files">
        {draw('filesWrap')}
      </Group>
    </SettingsPage>
  )
}
