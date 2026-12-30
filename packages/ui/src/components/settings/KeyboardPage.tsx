import { Fragment, type JSX } from 'react'
import { KEY_SETTINGS, keysBeside, PanelKeySetting, type KeySetting } from '../PanelKeySetting'
import { Button } from '../Button'
import { Group, Row, SettingsPage } from '../SettingsKit'
import type { SettingsPaneProps } from './data'
import { drawerOf, labelOf, type SettingRow } from './rows'

const OTHER_NAMES: Record<KeySetting, readonly string[]> = {
  panelKey: ['prefix', 'leader'],
  nextSessionKey: ['switch session'],
  previousSessionKey: ['switch session']
}

export const KEYBOARD_ROWS: readonly SettingRow[] = [
  ...KEY_SETTINGS.map(
    (setting): SettingRow => ({
      id: setting,
      keys: [setting],
      page: 'keyboard',
      group: 'Keyboard',
      label: labelOf(setting),
      names: ['shortcut', 'hotkey', ...OTHER_NAMES[setting]],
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
  ),
  {
    id: 'walkthrough',
    keys: [],
    page: 'keyboard',
    group: 'Keyboard',
    label: 'Walkthrough',
    names: ['General', 'tour', 'getting started', 'help'],
    draw: (data) => (
      <Row label="Walkthrough">
        <ShowWalkthrough data={data} />
      </Row>
    )
  }
]

function ShowWalkthrough({ data }: { data: SettingsPaneProps }): JSX.Element {
  return (
    <Button kind="quiet" data-settings-show-walkthrough onClick={data.onShowWalkthrough}>
      Show walkthrough
    </Button>
  )
}

/** Settings > Keyboard: Floti’s own keys, and the walkthrough. */
export function KeyboardPage({ data }: { data: SettingsPaneProps }): JSX.Element {
  const draw = drawerOf(KEYBOARD_ROWS, data)
  return (
    <SettingsPage
      section="keyboard"
      aside={<ShowWalkthrough data={data} />}
    >
      <Group name="keyboard" title="Keyboard" untitled>
        {KEY_SETTINGS.map((setting) => (
          <Fragment key={setting}>{draw(setting)}</Fragment>
        ))}
      </Group>
      <p className="mt-3 text-secondary text-fg-muted">
        Wait after the panel key to see more shortcuts. Press it twice to send the key to the program.
      </p>
    </SettingsPage>
  )
}
