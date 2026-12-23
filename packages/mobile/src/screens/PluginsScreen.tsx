import { Pressable, View } from 'react-native'
import { Icon } from '../components/Icon'
import { Island, Section } from '../components/Island'
import { HostRing } from '../components/Marks'
import { TabPage } from '../components/Page'
import { Text } from '../components/Text'
import { useHostDetails, useHostState, useStore } from '../hosts'
import { whyAway } from '../launch/reasons'
import { useAppNavigation } from '../navigation/types'
import { useAllPlugins, usePluginLists } from '../plugins'
import { PluginIcon } from '../plugins/PluginIcon'
import { type HostPlugins, type MobilePage, mobilePagesOf } from '../plugins/plugins'
import { makeStyles, space } from '../theme'

/** Every page a plugin marks for a phone, under the host it is on. */
export function PluginsScreen() {
  const styles = useStyles()
  const hosts = useAllPlugins()
  const lists = usePluginLists()
  const some = lists.some(({ plugins }) => mobilePagesOf(plugins).length > 0)
  const none = !some && lists.every(({ asOf }) => asOf !== null)
  return (
    <TabPage title="Plugins">
      {hosts.map((each) => (
        <HostPages key={each.host.id} plugins={each} />
      ))}
      {(some || none) && (
        <Text size="small" tone="fgSubtle" style={styles.note}>
          {some
            ? 'A plugin’s page shows here when the plugin marks it for the phone.'
            : 'None of your hosts has a plugin page for the phone.'}
        </Text>
      )}
    </TabPage>
  )
}

function HostPages({ plugins }: { plugins: HostPlugins }) {
  const styles = useStyles()
  const { plugins: listed, asOf, current } = useStore(plugins.list)
  const host = useHostDetails(plugins.host)
  const state = useHostState(plugins.host)
  const pages = mobilePagesOf(listed)
  if (!host || !state || (pages.length === 0 && asOf !== null)) return null
  return (
    <Section title={host.name} mark={<HostRing state={state} />}>
      {asOf === null ? (
        <Text size="small" tone="fgMuted" style={styles.note}>
          {whyAway(state, host) ?? 'Loading plugins…'}
        </Text>
      ) : (
        <Island>
          {pages.map((page) => (
            <PageRow key={`${page.plugin.id}/${page.surface}/${page.name}`} hostId={host.id} page={page} live={current} />
          ))}
        </Island>
      )}
    </Section>
  )
}

function PageRow({ hostId, page, live }: { hostId: string; page: MobilePage; live: boolean }) {
  const styles = useStyles()
  const navigation = useAppNavigation()
  const { plugin, surface, name, title } = page
  // It is the plugin's, and stands on the page it begins with.
  const badge = surface === 'panel' && plugin.badge ? plugin.badge : null
  return (
    <Pressable
      accessibilityRole="button"
      onPress={() => navigation.navigate('Plugin', { hostId, plugin: plugin.id, surface, name })}
      style={({ pressed }) => [styles.row, !live && styles.away, pressed && styles.pressed]}
    >
      <PluginIcon icon={plugin.icon} />
      <View style={styles.text}>
        <Text size="strong" numberOfLines={1}>
          {title}
        </Text>
        <Text size="meta" tone="fgSubtle" numberOfLines={1}>
          {plugin.name}
        </Text>
      </View>
      {badge !== null && (
        <View style={styles.badge}>
          <Text size="meta" tone="accentText">
            {badge > 99 ? '99+' : badge}
          </Text>
        </View>
      )}
      <Icon name="chevron" size={16} tone="fgSubtle" />
    </Pressable>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  note: { paddingHorizontal: space.xs },
  row: {
    minHeight: 64,
    flexDirection: 'row',
    alignItems: 'center',
    gap: space.md,
    paddingLeft: 14,
    paddingRight: space.md,
    paddingVertical: 11
  },
  away: { opacity: 0.5 },
  pressed: { backgroundColor: colors.hover },
  text: { flex: 1, minWidth: 0 },
  badge: {
    minWidth: 22,
    height: 22,
    alignItems: 'center',
    justifyContent: 'center',
    paddingHorizontal: 6,
    borderRadius: 11,
    backgroundColor: colors.accentSoft
  }
}))
