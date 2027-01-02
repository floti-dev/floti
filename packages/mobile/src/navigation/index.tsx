import { createBottomTabNavigator } from '@react-navigation/bottom-tabs'
import { createNavigationContainerRef, DefaultTheme, NavigationContainer, type Theme as NavigationTheme } from '@react-navigation/native'
import { createNativeStackNavigator, type NativeStackNavigationOptions } from '@react-navigation/native-stack'
import { useEffect, useMemo } from 'react'
import { Linking } from 'react-native'
import { ArtifactScreen } from '../artifacts/ArtifactScreen'
import { ArtifactShareSheet } from '../artifacts/ArtifactShareSheet'
import { ArtifactOrderSheet, ArtifactVersionsSheet } from '../artifacts/ArtifactSheets'
import { ArtifactsScreen } from '../artifacts/ArtifactsScreen'
import { HistoryScreen } from '../history/HistoryScreen'
import { useStore, useHosts } from '../hosts'
import { onTapped, tapped } from '../native/tapped'
import { readSessionLink } from '../notify/link'
import { readLink } from '../plugins/address'
import { pageKey } from '../plugins/open'
import type { HostsRuntime } from '../runtime/types'
import { AddPicturesSheet } from '../screens/AddPicturesSheet'
import { AddHostScreen } from '../screens/AddHostScreen'
import { AppearanceSheet } from '../screens/AppearanceSheet'
import { ConnectingScreen } from '../screens/ConnectingScreen'
import { AddHostByAddressScreen, EditHostScreen } from '../screens/HostFormScreens'
import { HostLevelsSheet } from '../screens/HostLevelsSheet'
import { HostScreen, KeyScreen, RemoveHostSheet } from '../screens/HostScreens'
import { GroupMenuSheet } from '../screens/GroupMenuSheet'
import { NewGroupSheet } from '../screens/NewGroupSheet'
import { NewSessionSheet } from '../screens/NewSessionSheet'
import { PicturesScreen } from '../screens/PicturesScreen'
import { PluginAskSheet } from '../screens/PluginAskSheet'
import { PluginMenuSheet, PluginScreen } from '../screens/PluginScreens'
import { PluginsScreen } from '../screens/PluginsScreen'
import { RouteOffSheet } from '../screens/RouteOffSheet'
import { SessionMenuSheet } from '../screens/SessionMenuSheet'
import { SessionsScreen } from '../screens/SessionsScreen'
import { SettingsScreen } from '../screens/SettingsScreen'
import { SpeechSheet } from '../screens/SpeechSheet'
import { TerminalKeysSheet } from '../screens/TerminalKeysSheet'
import { WelcomeScreen } from '../screens/WelcomeScreen'
import { LinkMenuSheet } from '../session/LinkMenuSheet'
import { ChangedFilesScreen } from '../session/ChangedFiles'
import { FileScreen } from '../session/FilePage'
import { SessionScreen } from '../session/SessionScreen'
import { TerminalMenuSheet } from '../terminals/TerminalMenuSheet'
import { TerminalScreen } from '../terminals/TerminalScreen'
import { motion, radius, type Theme, useReducedMotion, useTheme } from '../theme'
import { TabBar } from './TabBar'
import type { RootParams, TabParams } from './types'

const Stack = createNativeStackNavigator<RootParams>()
const Tab = createBottomTabNavigator<TabParams>()
const navigation = createNavigationContainerRef<RootParams>()

/** Opens the page a link names, as the home screen's and the notifications' do. Any app may send one, so it opens a page and does nothing in it. */
function follow(hosts: HostsRuntime, link: string | null | undefined) {
  const page = link ? readLink(link) : null
  if (page) navigation.navigate('Plugin', page)
  const session = link ? readSessionLink(link) : null
  if (!session) return
  hosts.get(session.hostId)?.opened.tapped(session.sessionId)
  navigation.navigate('Session', session)
}

export function Navigation() {
  const hosts = useHosts()
  const theme = useTheme()
  const reducedMotion = useReducedMotion()
  const look = useMemo(() => navigationTheme(theme), [theme])
  useEffect(() => {
    const listening = Linking.addEventListener('url', ({ url }) => {
      if (navigation.isReady()) follow(hosts, url)
    })
    const stop = onTapped(() => {
      if (navigation.isReady()) follow(hosts, tapped())
    })
    return () => {
      listening.remove()
      stop()
    }
  }, [hosts])
  const sheet: NativeStackNavigationOptions = {
    presentation: 'formSheet',
    animation: reducedMotion ? 'none' : 'slide_from_bottom',
    sheetAllowedDetents: 'fitToContents',
    sheetCornerRadius: radius.sheet,
    contentStyle: { backgroundColor: theme.colors.surface }
  }
  return (
    <NavigationContainer
      ref={navigation}
      theme={look}
      // The link the app was started with, and the notification.
      onReady={() => {
        void Linking.getInitialURL().then((link) => follow(hosts, link), () => {})
        follow(hosts, tapped())
      }}
    >
      <Stack.Navigator
        screenOptions={{
          headerShown: false,
          contentStyle: { backgroundColor: theme.colors.bg },
          // A page slides in over the one under it, which moves back a little.
          animation: reducedMotion ? 'none' : 'ios_from_right',
          animationDuration: motion.page
        }}
      >
        <Stack.Screen name="Tabs" component={Tabs} />
        <Stack.Screen name="Session" component={SessionScreen} />
        <Stack.Screen name="History" component={HistoryScreen} />
        <Stack.Screen name="Terminal" component={TerminalScreen} />
        <Stack.Screen name="File" component={FileScreen} />
        <Stack.Screen name="ChangedFiles" component={ChangedFilesScreen} />
        <Stack.Screen name="Artifact" component={ArtifactScreen} />
        <Stack.Screen name="ArtifactVersions" component={ArtifactVersionsSheet} options={sheet} />
        <Stack.Screen name="ArtifactShare" component={ArtifactShareSheet} options={sheet} />
        <Stack.Screen name="ArtifactOrder" component={ArtifactOrderSheet} options={sheet} />
        <Stack.Screen name="Plugin" component={PluginScreen} getId={({ params }) => pageKey(params)} />
        <Stack.Screen name="PluginMenu" component={PluginMenuSheet} options={sheet} />
        <Stack.Screen name="PluginAsk" component={PluginAskSheet} options={sheet} />
        <Stack.Screen name="AddHost" component={AddHostScreen} />
        <Stack.Screen name="AddHostByAddress" component={AddHostByAddressScreen} />
        <Stack.Screen name="Connecting" component={ConnectingScreen} />
        <Stack.Screen name="Host" component={HostScreen} />
        <Stack.Screen name="EditHost" component={EditHostScreen} />
        <Stack.Screen name="Key" component={KeyScreen} />
        <Stack.Screen name="Appearance" component={AppearanceSheet} options={sheet} />
        <Stack.Screen name="HostLevels" component={HostLevelsSheet} options={sheet} />
        <Stack.Screen name="RemoveHost" component={RemoveHostSheet} options={sheet} />
        <Stack.Screen name="RouteOff" component={RouteOffSheet} options={sheet} />
        <Stack.Screen name="NewSession" component={NewSessionSheet} options={sheet} />
        <Stack.Screen name="NewGroup" component={NewGroupSheet} options={sheet} />
        <Stack.Screen name="GroupMenu" component={GroupMenuSheet} options={sheet} />
        <Stack.Screen name="SessionMenu" component={SessionMenuSheet} options={sheet} />
        <Stack.Screen name="LinkMenu" component={LinkMenuSheet} options={sheet} />
        <Stack.Screen name="TerminalMenu" component={TerminalMenuSheet} options={sheet} />
        <Stack.Screen name="TerminalKeys" component={TerminalKeysSheet} options={sheet} />
        <Stack.Screen name="Speech" component={SpeechSheet} options={sheet} />
        <Stack.Screen name="AddPictures" component={AddPicturesSheet} options={sheet} />
        <Stack.Screen name="Pictures" component={PicturesScreen} options={{ animation: reducedMotion ? 'none' : 'fade' }} />
      </Stack.Navigator>
    </NavigationContainer>
  )
}

function Tabs() {
  const hosts = useStore(useHosts().hosts)
  if (hosts.length === 0) return <WelcomeScreen />
  return (
    <Tab.Navigator tabBar={(props) => <TabBar {...props} />} screenOptions={{ headerShown: false }}>
      <Tab.Screen name="Sessions" component={SessionsScreen} />
      <Tab.Screen name="Artifacts" component={ArtifactsScreen} />
      <Tab.Screen name="Plugins" component={PluginsScreen} />
      <Tab.Screen name="Settings" component={SettingsScreen} />
    </Tab.Navigator>
  )
}

function navigationTheme({ kind, colors }: Theme): NavigationTheme {
  return {
    ...DefaultTheme,
    dark: kind === 'dark',
    colors: {
      primary: colors.accent,
      background: colors.bg,
      card: colors.bg,
      text: colors.fg,
      border: colors.border,
      notification: colors.warn
    }
  }
}
