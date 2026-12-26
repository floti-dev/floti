import Constants from 'expo-constants'
import { View } from 'react-native'
import { Icon } from '../components/Icon'
import { Island, Row, Section } from '../components/Island'
import { HostRing } from '../components/Marks'
import { MenuItem } from '../components/MenuItem'
import { TabPage } from '../components/Page'
import { Text } from '../components/Text'
import { useHostsNow, useStore } from '../hosts'
import { appearance } from '../native/appearance'
import { notifying } from '../native/notifying'
import { targetOf } from '../hosts/address'
import { awayOf } from '../hosts/home'
import type { HostState } from '../runtime/types'
import { makeStyles, themeBy, type Tone } from '../theme'
import { useAppNavigation } from '../navigation/types'
import { Notifications } from '../notify/Notifications'

export function SettingsScreen() {
  const styles = useStyles()
  const navigation = useAppNavigation()
  const hosts = useHostsNow()
  const { theme } = useStore(appearance)
  return (
    <TabPage title="Settings">
      <Section title="Hosts">
        <View>
          <Island>
            {hosts.map(({ host, state }) => (
              <Row
                key={host.id}
                title={host.name}
                mark={<Icon name="screen" size={18} tone="fgMuted" />}
                {...(host.address && { detail: targetOf(host.address) })}
                onPress={() => navigation.navigate('Host', { hostId: host.id })}
              >
                <View style={styles.state}>
                  <HostRing state={state} />
                  <Text size="value" tone={toneOf(state)}>
                    {wordOf(state)}
                  </Text>
                </View>
              </Row>
            ))}
          </Island>
          <MenuItem icon="plus" label="Add a host" onPress={() => navigation.navigate('AddHost')} />
        </View>
      </Section>
      <Section title="This phone">
        <Island>
          <Row
            title="Appearance"
            mark={<Icon name="halves" size={18} tone="fgMuted" />}
            value={theme === null ? 'Match phone' : themeBy(theme).name}
            chooses
            onPress={() => navigation.navigate('Appearance')}
          />
          <Row
            title="SSH key"
            mark={<Icon name="key" size={18} tone="fgMuted" />}
            onPress={() => navigation.navigate('Key')}
          />
          {notifying.available && <Notifications />}
        </Island>
      </Section>
      <Text size="small" tone="fgSubtle">
        {`Floti ${Constants.expoConfig?.version ?? ''}`}
      </Text>
    </TabPage>
  )
}

function wordOf(state: HostState): string {
  if (state.state === 'online') return 'connected'
  if (awayOf(state)) return 'offline'
  return state.state === 'connecting' && state.after ? 'reconnecting' : 'connecting'
}

/** Only what is on its way back asks to be noticed. */
function toneOf(state: HostState): Tone {
  return state.state === 'connecting' && state.after && !awayOf(state) ? 'warn' : 'fgMuted'
}

const useStyles = makeStyles(() => ({
  state: { flexDirection: 'row', alignItems: 'center', gap: 6 }
}))
