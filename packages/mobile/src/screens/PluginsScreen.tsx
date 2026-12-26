import { Island, Row, Section } from '../components/Island'
import { HostRing } from '../components/Marks'
import { TabPage } from '../components/Page'
import { Text } from '../components/Text'
import { useHostDetails, useHostState, useStore } from '../hosts'
import { whyAway } from '../launch/reasons'
import { useAppNavigation } from '../navigation/types'
import { useAllPlugins, usePluginLists } from '../plugins'
import { PluginIcon } from '../plugins/PluginIcon'
import { type HostPlugins, type MobilePage, mobilePagesOf } from '../plugins/plugins'

/** Every page a plugin marks for a phone, under the host it is on. */
export function PluginsScreen() {
  const hosts = useAllPlugins()
  const lists = usePluginLists()
  const none = lists.every(({ plugins, asOf }) => asOf !== null && mobilePagesOf(plugins).length === 0)
  return (
    <TabPage title="Plugins">
      {hosts.map((each) => (
        <HostPages key={each.host.id} plugins={each} />
      ))}
      {none && (
        <Text size="secondary" tone="fgMuted">
          No plugin on your hosts has a page for the phone.
        </Text>
      )}
    </TabPage>
  )
}

function HostPages({ plugins }: { plugins: HostPlugins }) {
  const { plugins: listed, asOf, current } = useStore(plugins.list)
  const host = useHostDetails(plugins.host)
  const state = useHostState(plugins.host)
  const pages = mobilePagesOf(listed)
  if (!host || !state || (pages.length === 0 && asOf !== null)) return null
  return (
    <Section title={host.name} mark={<HostRing state={state} />}>
      {asOf === null ? (
        <Text size="small" tone="fgMuted">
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
  const navigation = useAppNavigation()
  const { plugin, surface, name, title } = page
  // It is the plugin's, and stands on the page it begins with.
  const badge = surface === 'panel' && plugin.badge ? plugin.badge : null
  return (
    <Row
      title={title}
      {...(plugin.name !== title && { detail: plugin.name })}
      mark={<PluginIcon icon={plugin.icon} tone={live ? 'fgMuted' : 'off'} />}
      {...(badge !== null && { value: badge > 99 ? '99+' : String(badge) })}
      away={!live}
      onPress={() => navigation.navigate('Plugin', { hostId, plugin: plugin.id, surface, name })}
    />
  )
}
