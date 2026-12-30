import { Fragment, type JSX } from 'react'
import { KEY_SETTINGS, keysBeside, PanelKeySetting } from '../PanelKeySetting'
import { Button } from '../Button'
import { Group, SettingsPage } from '../SettingsKit'
import type { SettingsPaneProps } from './data'
import { drawerOf, labelOf, type SettingRow } from './rows'

export const KEYBOARD_ROWS: readonly SettingRow[] = [
  ...KEY_SETTINGS.map(
    (setting): SettingRow => ({
      id: setting,
      keys: [setting],
      page: 'keyboard',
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

/** Settings > Keyboard: Floti’s own keys, and the walkthrough. */
export function KeyboardPage({ data }: { data: SettingsPaneProps }): JSX.Element {
  const draw = drawerOf(KEYBOARD_ROWS, data)
  return (
    <SettingsPage
      section="keyboard"
      aside={
        <Button kind="quiet" data-settings-show-walkthrough onClick={data.onShowWalkthrough}>
          Show walkthrough
        </Button>
      }
    >
      <Group name="keyboard" title="Keyboard" untitled>
        {KEYBOARD_ROWS.map((row) => (
          <Fragment key={row.id}>{draw(row.id)}</Fragment>
        ))}
      </Group>
      <p className="mt-3 text-secondary text-fg-muted">
        Wait after the panel key to see more shortcuts. Press it twice to send the key to the program.
      </p>
    </SettingsPage>
  )
}
