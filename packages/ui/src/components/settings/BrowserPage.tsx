import type { JSX } from 'react'
import { browserSearchName, BROWSER_SEARCH_ENGINES, type BrowserReach, type BrowserSearch } from '@floti/core/types'
import { Checkbox } from '../Checkbox'
import { CheckRow, Group, Row, Select } from '../SettingsKit'
import type { SettingsPaneProps } from './data'
import { labelOf, hintOf, drawerOf, type SettingRow } from './rows'

export const BROWSER_ROWS: readonly SettingRow[] = [
  {
    id: 'browserReach',
    keys: ['browserReach'],
    page: 'browser',
    group: 'Browser',
    label: labelOf('browserReach'),
    draw: ({ browserReach: reach, onBrowserReachChange: onReachChange }) => (
      <Row label={labelOf('browserReach')} hint={hintOf('browserReach', reach)}>
        <Select
          value={reach}
          label="Allowed sites"
          data-settings-browser-reach={reach}
          onChange={(value) => onReachChange(value as BrowserReach)}
        >
          <option value="web">All sites</option>
          <option value="local">Localhost only</option>
        </Select>
      </Row>
    )
  },
  {
    id: 'browserSearch',
    keys: ['browserSearch'],
    page: 'browser',
    group: 'Browser',
    label: labelOf('browserSearch'),
    draw: ({ browserSearch: search, onBrowserSearchChange: onSearchChange }) => (
      <Row label={labelOf('browserSearch')} hint={hintOf('browserSearch', search)}>
        <Select
          value={search}
          label={labelOf('browserSearch')}
          data-settings-browser-search={search}
          onChange={(value) => onSearchChange(value as BrowserSearch)}
        >
          {BROWSER_SEARCH_ENGINES.map((choice) => (
            <option key={choice} value={choice}>
              {browserSearchName(choice) ?? 'Off'}
            </option>
          ))}
        </Select>
      </Row>
    )
  },
  {
    id: 'browserMcpLocalOnly',
    keys: ['browserMcpLocalOnly'],
    page: 'browser',
    group: 'Sessions in this browser',
    label: labelOf('browserMcpLocalOnly'),
    draw: ({ browserMcpLocalOnly: mcpLocalOnly, onBrowserMcpLocalOnlyChange: onMcpLocalOnlyChange }) => (
      <CheckRow
        label={labelOf('browserMcpLocalOnly')}
        hint={hintOf('browserMcpLocalOnly', mcpLocalOnly)}
      >
        <span data-settings-browser-mcp-local={String(mcpLocalOnly)}>
          <Checkbox
            checked={mcpLocalOnly}
            onChange={() => onMcpLocalOnlyChange(!mcpLocalOnly)}
            label={labelOf('browserMcpLocalOnly')}
          />
        </span>
      </CheckRow>
    )
  }
]

/**
 * The browser pane's posture on this desktop, and how far agents may take it.
 *
 * Three rows, because there are three decisions this desktop makes: where the
 * pane may go at all, what the address bar does with a phrase, and whether
 * Agents' browser tools are held to localhost when the pane is not. Whether a
 * host's sessions get the browser tools at all is that host's (Floti host ›
 * Tools), and the group says so. Everything else about the pane - downloads
 * denied, every permission but clipboard writing and fullscreen denied,
 * self-signed certificates accepted for loopback and nowhere else - is not a
 * setting and never will be. Those are the app's postures, and a posture with
 * a switch on it is a posture somebody turns off on the afternoon it gets in
 * their way.
 *
 * The two reach rows are worded as a pair, because the rule between them is
 * an intersection and the failure to avoid is somebody setting the second and
 * believing it widened the first.
 */
export function BrowserPage({ data }: { data: SettingsPaneProps }): JSX.Element {
  const { onShowSection } = data
  const onShowTools = onShowSection === undefined ? undefined : () => onShowSection('tools')
  const draw = drawerOf(BROWSER_ROWS, data)
  return (
    <>
      <Group name="browser" title="Browser" untitled>
        {draw('browserReach')}

        {draw('browserSearch')}
      </Group>

      <Group name="browser-claude" title="Sessions in this browser">
        {/* Not disabled when a host's browser tools are off, deliberately. The
            value is a standing preference: somebody who has confined the tools
            and then turns them off for an afternoon should find them still
            confined when they turn them back on, and a control that greys out
            is a control whose state people stop trusting. */}
        {draw('browserMcpLocalOnly')}
        <p
          data-settings-browser-tools-pointer
          className="mt-2 text-secondary text-fg-muted"
        >
          To turn the browser tools off, see{' '}
          {onShowTools === undefined ? (
            'Floti host › Tools'
          ) : (
            <button type="button" onClick={onShowTools} className="text-accent-text hover:underline">
              Floti host › Tools
            </button>
          )}
          .
        </p>
      </Group>
    </>
  )
}
