import Constants from 'expo-constants'
import { Pressable, View } from 'react-native'
import { Icon } from '../components/Icon'
import { Island, Row, Section } from '../components/Island'
import { HostRing } from '../components/Marks'
import { TabPage } from '../components/Page'
import { Text } from '../components/Text'
import { useHostsNow } from '../hosts'
import { notifying } from '../native/notifying'
import { targetOf } from '../hosts/address'
import { awayOf } from '../hosts/home'
import type { HostState } from '../runtime/types'
import { makeStyles, space } from '../theme'
import { useAppNavigation } from '../navigation/types'
import { Notifications } from '../notify/Notifications'

export function SettingsScreen() {
  const styles = useStyles()
  const navigation = useAppNavigation()
  const hosts = useHostsNow()
  return (
    <TabPage title="Settings">
      <Section title="Hosts">
        <Island>
          {hosts.map(({ host, state }) => (
            <Row
              key={host.id}
              title={host.name}
              {...(host.address && { detail: targetOf(host.address) })}
              onPress={() => navigation.navigate('Host', { hostId: host.id })}
            >
              <View style={styles.state}>
                <HostRing state={state} />
                <Text size="meta" tone={state.state === 'online' ? 'fgSubtle' : 'warn'}>
                  {wordOf(state)}
                </Text>
              </View>
            </Row>
          ))}
          <Pressable
            accessibilityRole="button"
            onPress={() => navigation.navigate('AddHost')}
            style={({ pressed }) => [styles.add, pressed && styles.pressed]}
          >
            <Icon name="plus" size={18} tone="accentText" />
            <Text tone="accentText">Add a host</Text>
          </Pressable>
        </Island>
      </Section>
      <Section title="This phone">
        <Island>
          <Row
            title="SSH key"
            mark={<Icon name="key" tone="fgMuted" />}
            onPress={() => navigation.navigate('Key')}
          />
          {notifying.available && <Notifications />}
        </Island>
      </Section>
      <Text size="meta" tone="fgSubtle" mono style={styles.about}>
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

const useStyles = makeStyles(({ colors }) => ({
  state: { flexDirection: 'row', alignItems: 'center', gap: 7 },
  add: { minHeight: 58, flexDirection: 'row', alignItems: 'center', gap: space.md, paddingHorizontal: space.lg },
  pressed: { backgroundColor: colors.hover },
  about: { paddingHorizontal: space.xs }
}))
