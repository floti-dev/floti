import { useIsFocused } from '@react-navigation/native'
import { useEffect, useRef, useState } from 'react'
import { processColor, StyleSheet, View } from 'react-native'
import { KeyboardAvoidingView } from 'react-native-keyboard-controller'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { pluginPages } from '../../modules/plugin-page/src'
import type { PluginInfo, PluginPanelActionIcon } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Button, Buttons } from '../components/Button'
import { Empty } from '../components/Empty'
import type { IconName } from '../components/Icon'
import { IconButton } from '../components/IconButton'
import { Loading } from '../components/Loading'
import { MenuItem } from '../components/MenuItem'
import { PageHeader } from '../components/PageHeader'
import { Sheet } from '../components/Sheet'
import { Text } from '../components/Text'
import { useHostDetails, useHostState, useStore } from '../hosts'
import { type PageProps, useAppNavigation } from '../navigation/types'
import { useHostPlugins } from '../plugins'
import { linkTo, type PageAddress, pathOf } from '../plugins/address'
import type { Kept } from '../plugins/files'
import { namePage, pageNamed } from '../plugins/open'
import { openAgain, type Opening, openingOf } from '../plugins/opening'
import { PluginIcon } from '../plugins/PluginIcon'
import { PluginPage, type PageState } from '../plugins/PluginPage'
import type { HostPlugins } from '../plugins/plugins'
import type { Host, HostState } from '../runtime/types'
import { Away } from '../session/Away'
import { makeStyles, radius, useTheme } from '../theme'

/** The desktop's names for a header's icons, as the app draws them. */
const ACTION_ICONS: Record<PluginPanelActionIcon, IconName> = {
  refresh: 'refresh',
  plus: 'plus',
  search: 'search',
  list: 'list',
  settings: 'gear',
  external: 'external',
  pin: 'pin',
  edit: 'pencil',
  trash: 'trash',
  link: 'link',
  eye: 'eye'
}

/** With more than this many, a page's actions go in its menu. */
const ACTIONS_IN_HEADER = 2

const NO_PARAMS = {}

/** One page of a plugin, whole, under Floti's header. */
export function PluginScreen({ route }: PageProps<'Plugin'>) {
  const plugins = useHostPlugins(route.params.hostId)
  const host = useHostDetails(plugins?.host ?? null)
  const state = useHostState(plugins?.host ?? null)
  if (!plugins || !host || !state) {
    return (
      <>
        <PageHeader title="Plugin" />
        <Empty title="This computer was removed" />
      </>
    )
  }
  return <OnHost plugins={plugins} host={host} state={state} route={route.params} />
}

interface OnHostProps {
  plugins: HostPlugins
  host: Host
  state: HostState
  route: PageProps<'Plugin'>['route']['params']
}

function OnHost({ plugins, host, state, route }: OnHostProps) {
  const { asOf, current } = useStore(plugins.list)
  const plugin = plugins.get(route.plugin)
  const page = plugin && pageOf(plugin, route)
  if (plugin && page) {
    return <Page plugins={plugins} host={host} state={state} route={route} plugin={plugin} page={page} current={current} />
  }
  return (
    <>
      <PageHeader title={plugin?.name ?? 'Plugin'} detail={host.name} />
      {state.state !== 'online' && <Away host={host} state={state} asOf={null} onRetry={() => plugins.host.retry()} />}
      {asOf === null ? (
        state.state === 'online' && <Loading />
      ) : (
        <Empty title="This page is gone">{`Its plugin was removed or turned off on ${host.name}, or no longer has it for the phone.`}</Empty>
      )}
    </>
  )
}

/** The page as its host lists it, or null for one that is not there for a phone. */
function pageOf(plugin: PluginInfo, { surface, name }: PageAddress) {
  if (!plugin.enabled || plugin.error !== null) return null
  const named = <Page,>(all: Record<string, Page>) => (Object.hasOwn(all, name) ? all[name] : undefined)
  const panel = surface === 'panel' ? named(plugin.panels) : undefined
  const page = panel ?? (surface === 'tab' ? named(plugin.tabs) : undefined)
  const path = page?.mobile === true && plugin.id !== null ? pathOf(page.url, plugin.id) : null
  if (!page || path === null) return null
  return { title: page.title, path, actions: panel?.actions ?? [] }
}

interface PageOnHostProps extends OnHostProps {
  plugin: PluginInfo
  page: NonNullable<ReturnType<typeof pageOf>>
  current: boolean
}

function Page({ plugins, host, state, route, plugin, page, current }: PageOnHostProps) {
  const styles = useStyles()
  const { bottom } = useSafeAreaInsets()
  const focused = useIsFocused()
  const { hostId, surface, name, params = NO_PARAMS } = route
  const [address] = useState<PageAddress>({ hostId, plugin: route.plugin, surface, name })
  const files = plugins.files(route.plugin)
  const kept = useKept(plugins, route.plugin)
  const [failed, setFailed] = useState(false)
  const [opening, setOpening] = useState<Opening | null>(null)
  const [shown, setShown] = useState<{ turn: number; state: PageState }>({ turn: 0, state: 'loading' })
  const [named, setNamed] = useState<{ turn: number; title: string | null } | null>(null)

  const known = { current, contentHash: plugin.contentHash, revision: plugin.revision, kept, failed }
  const next = openingOf(opening, known)
  if (next !== opening) {
    setOpening(next)
    setFailed(false)
  }
  const turn = opening?.turn ?? 0
  const pageState = shown.turn === turn ? shown.state : 'loading'
  const reload = () => {
    setOpening(openAgain(opening, known))
    setFailed(false)
  }

  // Once it is on the screen the rest of the plugin's pages are fetched, for when the host is away.
  const { contentHash } = plugin
  const isShown = pageState === 'shown'
  useEffect(() => {
    if (!current || !isShown || contentHash === undefined) return
    // It is tried again when the page is next opened.
    files.fetchAhead(contentHash).catch(() => console.warn('Failed keeping a plugin’s pages'))
  }, [current, isShown, contentHash, files])

  const view = useRef<{ event(name: string, data: unknown): void }>(null)
  const latest = useRef(reload)
  useEffect(() => {
    latest.current = reload
  })
  const action = (id: string) => view.current?.event('action', { id })
  const [onScreen, setOnScreen] = useState(0)
  useEffect(() => {
    const { id, close } = namePage({
      action: (each) => view.current?.event('action', { id: each }),
      reload: () => latest.current()
    })
    setOnScreen(id)
    return close
  }, [])

  const title = (named?.turn === turn ? named.title : null) ?? route.title ?? page.title
  // One opened to show something of its plugin's cannot be opened again by its name alone.
  const pinnable = Object.keys(params).length === 0
  const away = state.state !== 'online'
  const inHeader = page.actions.length <= ACTIONS_IN_HEADER ? page.actions : []
  return (
    <View style={styles.fill}>
      <PageHeader title={title} detail={`${plugin.name} · ${host.name}`}>
        {inHeader.map((each) => (
          <IconButton key={each.id} icon={ACTION_ICONS[each.icon]} label={each.title} onPress={() => action(each.id)} />
        ))}
        <MenuButton address={address} page={onScreen} title={pinnable ? page.title : title} pinnable={pinnable} />
      </PageHeader>
      {away && (
        <Away
          host={host}
          state={state}
          asOf={null}
          note={opening && (opening.away ? 'This page is the copy on your phone.' : 'This page can’t load anything new.')}
          onRetry={() => plugins.host.retry()}
        />
      )}
      {/* The keyboard covers the inset the page is kept clear of. */}
      <KeyboardAvoidingView behavior="padding" keyboardVerticalOffset={-bottom} style={styles.fill}>
        <View style={styles.sheet}>
          <View style={[styles.page, { marginBottom: bottom }]}>
            {!pluginPages.supported ? (
              <Empty title="This phone can’t show plugin pages">Update Android System WebView, then reopen Floti.</Empty>
            ) : opening === null ? (
              away && kept === null ? (
                <Empty title="This page isn’t on your phone yet">{`${host.name} is not connected.`}</Empty>
              ) : (
                <Loading />
              )
            ) : pageState === 'notLoaded' || pageState === 'ended' ? (
              <Empty
                title={pageState === 'ended' ? 'This page stopped' : 'This page didn’t load'}
                action={<Button small icon="refresh" label="Reload" onPress={reload} />}
              />
            ) : (
              <>
                <PluginPage
                  key={turn}
                  ref={view}
                  plugins={plugins}
                  address={address}
                  path={page.path}
                  title={title}
                  params={params}
                  contentHash={opening.contentHash}
                  focused={focused}
                  onState={(each) => setShown({ turn, state: each })}
                  onTitle={(each) => setNamed({ turn, title: each })}
                  onOffline={() => setFailed(true)}
                />
                {pageState === 'loading' && (
                  <View pointerEvents="none" style={StyleSheet.absoluteFill}>
                    <Loading />
                  </View>
                )}
              </>
            )}
          </View>
        </View>
      </KeyboardAvoidingView>
    </View>
  )
}

/** What the phone keeps of a plugin, or undefined until it is read. */
function useKept(plugins: HostPlugins, plugin: string): Kept | null | undefined {
  const [kept, setKept] = useState<Kept | null>()
  useEffect(() => {
    let shown = true
    void plugins
      .files(plugin)
      .kept()
      .then((each) => {
        if (shown) setKept(each)
      })
    return () => {
      shown = false
    }
  }, [plugins, plugin])
  return kept
}

interface MenuButtonProps {
  address: PageAddress
  page: number
  title: string
  pinnable: boolean
}

function MenuButton({ address, ...rest }: MenuButtonProps) {
  const navigation = useAppNavigation()
  return <IconButton icon="more" label="Page menu" onPress={() => navigation.navigate('PluginMenu', { ...address, ...rest })} />
}

/** What can be done with a page: its plugin's own actions where the header has no room, Reload, and the home screen. */
export function PluginMenuSheet({ navigation, route }: PageProps<'PluginMenu'>) {
  const { colors } = useTheme()
  const { hostId, plugin: id, surface, name, page, title, pinnable } = route.params
  const plugins = useHostPlugins(hostId)
  const host = useHostDetails(plugins?.host ?? null)
  // It stays while the sheet closes over a plugin that is gone.
  const [plugin] = useState(() => plugins?.get(id) ?? null)
  const canPin = useCanPin()
  const [refused, setRefused] = useState(false)
  const close = () => navigation.goBack()
  if (!plugin || !host) {
    return (
      <Sheet title="This page is gone">
        <Buttons>
          <Button label="Close" onPress={close} />
        </Buttons>
      </Sheet>
    )
  }
  const actions = pageOf(plugin, route.params)?.actions ?? []
  const pin = () => {
    const link = linkTo({ hostId, plugin: id, surface, name })
    pluginPages.pin(link, title, plugin.icon, colorOf(colors.fg), colorOf(colors.surfaceRaised)).then(
      (asked) => (asked ? close() : setRefused(true)),
      () => setRefused(true)
    )
  }
  return (
    <Sheet title={title} detail={[plugin.name, plugin.version, `· ${host.name}`].filter(Boolean).join(' ')} mark={<PluginIcon icon={plugin.icon} />}>
      <View>
        {actions.length > ACTIONS_IN_HEADER &&
          actions.map((each) => (
            <MenuItem
              key={each.id}
              icon={ACTION_ICONS[each.icon]}
              label={each.title}
              onPress={() => {
                close()
                pageNamed(page)?.action(each.id)
              }}
            />
          ))}
        <MenuItem
          icon="refresh"
          label="Reload page"
          onPress={() => {
            close()
            pageNamed(page)?.reload()
          }}
        />
        {canPin && pinnable && <MenuItem icon="phone" label="Add to home screen" onPress={pin} />}
        {refused && (
          <Text size="small" tone="danger" accessibilityLiveRegion="polite">
            Your home screen didn’t take it.
          </Text>
        )}
      </View>
    </Sheet>
  )
}

const colorOf = (color: string) => processColor(color) as number

function useCanPin(): boolean {
  const [can, setCan] = useState(false)
  useEffect(() => {
    let shown = true
    pluginPages.canPin().then(
      (answer) => {
        if (shown) setCan(answer)
      },
      () => {}
    )
    return () => {
      shown = false
    }
  }, [])
  return can
}

const useStyles = makeStyles(({ colors }) => ({
  fill: { flex: 1, backgroundColor: colors.bg },
  // It runs down behind the phone's own bar.
  sheet: {
    flex: 1,
    marginTop: 6,
    overflow: 'hidden',
    borderTopLeftRadius: radius.sheet,
    borderTopRightRadius: radius.sheet,
    backgroundColor: colors.surface
  },
  page: { flex: 1 }
}))
