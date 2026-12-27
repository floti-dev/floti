import { type Ref, useEffect, useImperativeHandle, useRef, useState } from 'react'
import { AppState, Linking, StyleSheet } from 'react-native'
import { type PluginPageHandle, PluginPageView } from '../../modules/plugin-page/src'
import { useAppNavigation } from '../navigation/types'
import { useStore } from '../hosts'
import { clock } from '../session/clock'
import { useTheme } from '../theme'
import type { PageAddress } from './address'
import { PageCalls, type Params } from './calls'
import { readFace } from './faces'
import { outerPage, pluginOrigin } from './origin'
import type { HostPlugins } from './plugins'
import { BRIDGE, PRIMITIVES } from './runtime.generated'
import { PLUGIN_HEADERS, refusal, serve } from './serve'
import { pageTheme } from './theme'
import { fromBuffer, toBuffer } from './wrapper/buffer'
import type { FromWrapper, ToWrapper } from './wrapper/messages'

export type PageState = 'loading' | 'shown' | 'notLoaded' | 'ended'

interface PluginPageProps {
  ref?: Ref<{ event(name: string, data: unknown): void }>
  plugins: HostPlugins
  address: PageAddress
  /** The page's path on its plugin's origin. */
  path: string
  title: string
  params: Params
  /** Which files it is made of, as `PageFiles.read` takes it. */
  contentHash: string | null | undefined
  /** It is the page in front. */
  focused: boolean
  onState: (state: PageState) => void
  onTitle: (title: string | null) => void
  /** A call failed because the host is away. */
  onOffline: () => void
}

/** A plugin's page, from its first request to its end. Loaded again, it is another of these. */
export function PluginPage(props: PluginPageProps) {
  const { ref, plugins, address, path, title, params, contentHash, focused } = props
  const { hostId, plugin, surface, name } = address
  const navigation = useAppNavigation()
  const theme = useTheme()
  const view = useRef<PluginPageHandle>(null)
  const latest = useRef(props)
  const themeNow = useRef(theme)
  useEffect(() => {
    latest.current = props
    themeNow.current = theme
  })
  const visible = useInFront() && focused

  const [origin] = useState(() => pluginOrigin(hostId, plugin))
  const [page] = useState({ ...outerPage, origin, headers: PLUGIN_HEADERS })
  // A view that has gone takes nothing more, and needs nothing.
  const [send] = useState(() => (message: ToWrapper) => {
    view.current?.send(new Uint8Array(toBuffer(message))).catch(() => {})
  })
  const [calls] = useState(
    () =>
      new PageCalls({
        host: plugins.host,
        page: address,
        clock,
        plugin: () => {
          const now = plugins.get(plugin)
          return now?.enabled === true && now.error === null ? now : null
        },
        openPage: (opened) =>
          navigation.navigate('Plugin', { hostId, plugin, surface: 'tab', name: opened.name, params: opened.params, title: opened.title }),
        openLink: (url) => void Linking.openURL(url).catch(() => {}),
        answer: (id, answer) => send({ t: 'result', id, ...answer }),
        offline: () => latest.current.onOffline(),
        inFront: () => navigation.isFocused() && AppState.currentState === 'active',
        secretRefusedAt: () => plugins.secretRefusedAt(plugin),
        secretAskedAgain: () => plugins.secretAskedAgain(plugin)
      })
  )
  useEffect(
    () => plugins.open({ plugin, calls, event: (event, data) => send({ t: 'event', name: event, data }) }),
    [plugins, plugin, calls, send]
  )
  useImperativeHandle(ref, () => ({ event: (event, data) => send({ t: 'event', name: event, data }) }), [send])
  useEffect(() => send({ t: 'event', name: 'theme', data: pageTheme(theme) }), [send, theme])
  useEffect(() => send({ t: 'event', name: 'visibility', data: visible }), [send, visible])
  useAsks(plugins, plugin, calls, visible)

  // Each message is taken by itself, and they are heard in the order they came.
  const heard = useRef(Promise.resolve())
  const hear = (id: number, tapped: number) => {
    const taking = view.current?.take(id).catch(() => null) ?? null
    heard.current = heard.current.then(async () => {
      const bytes = await taking
      if (!bytes) return
      const message = fromBuffer(new Uint8Array(bytes).buffer) as FromWrapper
      switch (message.t) {
        case 'ready':
          return send({
            t: 'open',
            url: `${origin}${path}`,
            title,
            context: { plugin, surface, name, params },
            theme: pageTheme(themeNow.current),
            visible
          })
        case 'page':
          return latest.current.onState(message.state)
        case 'title':
          return latest.current.onTitle(message.title)
        case 'call':
          return calls.call(message.id, message.method, message.args, { active: message.active, at: message.at, tapped })
        case 'cancel':
          return calls.cancel(message.id)
      }
    })
  }
  const answer = async (id: number, asked: string) => {
    const files = plugins.files(plugin)
    const served = await serve(
      asked,
      { bridge: BRIDGE, primitives: PRIMITIVES, face: readFace },
      () => pageTheme(themeNow.current),
      (file) => files.read(file, contentHash)
    ).catch(() => refusal(500, 'Floti could not read this file'))
    await view.current?.answer(id, served.status, served.contentType, served.body)
  }
  return (
    <PluginPageView
      ref={view}
      style={StyleSheet.absoluteFill}
      page={page}
      onAsked={({ nativeEvent: { id, path: asked } }) => void answer(id, asked).catch(() => {})}
      onSaid={({ nativeEvent: { id, tapped } }) => hear(id, tapped)}
      onStopped={() => latest.current.onState('ended')}
    />
  )
}

/** Shows the user what the host asks for this page, once it is the page in front. Each ask is shown once. */
function useAsks(plugins: HostPlugins, plugin: string, calls: PageCalls, visible: boolean) {
  const navigation = useAppNavigation()
  const asks = useStore(plugins.asks)
  const shown = useRef(new Set<string>())
  useEffect(() => {
    if (!visible) return
    const ask = asks.find(
      (each) =>
        each.plugin === plugin &&
        !shown.current.has(each.requestId) &&
        calls.waitsFor(each.kind === 'secret' ? 'secrets.request' : 'sessions.start')
    )
    if (!ask) return
    shown.current.add(ask.requestId)
    navigation.navigate('PluginAsk', { hostId: plugins.host.id, requestId: ask.requestId })
  }, [asks, visible, plugin, calls, plugins, navigation])
}

function useInFront(): boolean {
  const [inFront, setInFront] = useState(AppState.currentState !== 'background')
  useEffect(() => {
    const listening = AppState.addEventListener('change', (state) => setInFront(state === 'active'))
    return () => listening.remove()
  }, [])
  return inFront
}
