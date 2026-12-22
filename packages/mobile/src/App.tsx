import * as SplashScreen from 'expo-splash-screen'
import { useEffect, useState } from 'react'
import { View } from 'react-native'
import { GestureHandlerRootView } from 'react-native-gesture-handler'
import { KeyboardProvider } from 'react-native-keyboard-controller'
import { SafeAreaProvider } from 'react-native-safe-area-context'
import { Text } from './components/Text'
import { HostsProvider } from './hosts'
import { startHosts } from './native/start'
import { Navigation } from './navigation'
import type { HostsRuntime } from './runtime/types'
import { space, ThemeProvider } from './theme'

// The splash stays until the saved hosts are read, so no page is drawn twice.
void SplashScreen.preventAutoHideAsync()
const starting = startHosts()

export function App() {
  return (
    <GestureHandlerRootView style={{ flex: 1 }}>
      <SafeAreaProvider>
        <KeyboardProvider>
          <ThemeProvider>
            <Started />
          </ThemeProvider>
        </KeyboardProvider>
      </SafeAreaProvider>
    </GestureHandlerRootView>
  )
}

function Started() {
  const [hosts, setHosts] = useState<HostsRuntime | null>(null)
  const [failure, setFailure] = useState<string | null>(null)
  useEffect(() => {
    starting
      .then(setHosts, (error: unknown) => setFailure(error instanceof Error ? error.message : String(error)))
      .finally(() => void SplashScreen.hideAsync())
  }, [])
  if (failure !== null) return <CouldNotStart reason={failure} />
  if (!hosts) return null
  return (
    <HostsProvider hosts={hosts}>
      <Navigation />
    </HostsProvider>
  )
}

function CouldNotStart({ reason }: { reason: string }) {
  return (
    <View style={{ flex: 1, justifyContent: 'center', gap: space.sm, padding: space.xxl }}>
      <Text size="title">Floti could not read its hosts</Text>
      <Text tone="fgMuted">
        This phone's secure storage did not open. Unlock the phone, close Floti and open it again.
      </Text>
      <Text size="small" tone="fgSubtle">
        {reason}
      </Text>
    </View>
  )
}
