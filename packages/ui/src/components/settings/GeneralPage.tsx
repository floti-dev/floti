import { Fragment, type JSX } from 'react'
import { KEY_SETTINGS, keysBeside, PanelKeySetting } from '../PanelKeySetting'
import { Action, Actions, Group } from '../SettingsKit'
import type { SettingsPaneProps } from './data'
import { labelOf, type SettingRow } from './rows'

export const GENERAL_ROWS: readonly SettingRow[] = [
  ...KEY_SETTINGS.map(
    (setting): SettingRow => ({
      id: setting,
      keys: [setting],
      page: 'general',
      group: 'Keyboard',
      label: labelOf(setting),
      draw: ({ keys }) => (
        <PanelKeySetting
          setting={setting}
          value={keys.values[setting]}
          taken={keysBeside(setting, keys.values)}
          onChange={(next) => keys.onChange(setting, next)}
          record={(onHeard) => keys.record(setting, onHeard)}
          onGiveUp={keys.onGiveUp}
        />
      )
    })
  )
]

/** Settings > General: Floti’s own keys, and the walkthrough. */
export function GeneralPage({ data }: { data: SettingsPaneProps }): JSX.Element {
  return (
    <>
      <Group name="keyboard" title="Keyboard">
        {GENERAL_ROWS.map((row) => (
          <Fragment key={row.id}>{row.draw?.(data)}</Fragment>
        ))}
      </Group>
      <Group name="walkthrough" title="Walkthrough">
        <Actions>
          <Action data-settings-show-walkthrough onClick={data.onShowWalkthrough}>
            Show the walkthrough
          </Action>
        </Actions>
      </Group>
    </>
  )
}
