import * as SplashScreen from 'expo-splash-screen'
import { useEffect, useState } from 'react'
import { AppState, View } from 'react-native'
import { GestureHandlerRootView } from 'react-native-gesture-handler'
import { KeyboardProvider } from 'react-native-keyboard-controller'
import { SafeAreaProvider } from 'react-native-safe-area-context'
import { ArtifactsProvider } from './artifacts'
import type { Artifacts } from './artifacts/artifacts'
import { Details } from './components/Details'
import { Text } from './components/Text'
import { HostsProvider, useStore } from './hosts'
import { appearance } from './native/appearance'
import { startArtifacts } from './native/artifacts'
import { startPages } from './native/pages'
import { startPlugins } from './native/plugins'
import { startHosts } from './native/start'
import { Navigation } from './navigation'
import { PagesProvider } from './pages'
import type { Pages } from './pages/pages'
import { PluginsProvider } from './plugins'
import type { Plugins } from './plugins/plugins'
import type { HostsRuntime } from './runtime/types'
import { space, ThemeProvider } from './theme'

// The splash stays until the saved hosts are read, so no page is drawn twice.
void SplashScreen.preventAutoHideAsync()
const start = () =>
  startHosts().then((hosts) => ({ hosts, plugins: startPlugins(hosts), artifacts: startArtifacts(hosts), pages: startPages(hosts) }))
const starting = start()

export function App() {
  const choice = useStore(appearance)
  return (
    <GestureHandlerRootView style={{ flex: 1 }}>
      <SafeAreaProvider>
        <KeyboardProvider>
          <ThemeProvider choice={choice}>
            <Started />
          </ThemeProvider>
        </KeyboardProvider>
      </SafeAreaProvider>
    </GestureHandlerRootView>
  )
}

function Started() {
  const [started, setStarted] = useState<{ hosts: HostsRuntime; plugins: Plugins; artifacts: Artifacts; pages: Pages } | null>(null)
  const [failure, setFailure] = useState<string | null>(null)
  useEffect(() => {
    let failed = false
    const open = (opening: typeof starting) => {
      failed = false
      const fail = (error: unknown) => {
        failed = true
        setFailure(error instanceof Error ? error.message : String(error))
      }
      opening.then(setStarted, fail).finally(() => void SplashScreen.hideAsync())
    }
    open(starting)
    // The phone may have been locked.
    const listening = AppState.addEventListener('change', (state) => {
      if (state === 'active' && failed) open(start())
    })
    return () => listening.remove()
  }, [])
  if (!started) return failure === null ? null : <CouldNotStart reason={failure} />
  return (
    <HostsProvider hosts={started.hosts}>
      <PluginsProvider plugins={started.plugins}>
        <ArtifactsProvider artifacts={started.artifacts}>
          <PagesProvider pages={started.pages}>
            <Navigation />
          </PagesProvider>
        </ArtifactsProvider>
      </PluginsProvider>
    </HostsProvider>
  )
}

function CouldNotStart({ reason }: { reason: string }) {
  return (
    <View style={{ flex: 1, justifyContent: 'center', gap: space.sm, padding: space.xxl }}>
      <Text size="title">Couldn’t open your hosts</Text>
      <Text tone="fgMuted">Unlock the phone, then reopen Floti.</Text>
      <Details>{reason}</Details>
    </View>
  )
}
