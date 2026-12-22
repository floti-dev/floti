import { createBottomTabNavigator } from '@react-navigation/bottom-tabs'
import { DefaultTheme, NavigationContainer, type Theme as NavigationTheme } from '@react-navigation/native'
import { createNativeStackNavigator, type NativeStackNavigationOptions } from '@react-navigation/native-stack'
import { useMemo } from 'react'
import { useStore, useHosts } from '../hosts'
import { ConnectingScreen } from '../screens/ConnectingScreen'
import { AddHostScreen, EditHostScreen } from '../screens/HostFormScreens'
import { HostScreen, KeyScreen, RemoveHostSheet } from '../screens/HostScreens'
import { NewSessionSheet } from '../screens/NewSessionSheet'
import { SessionMenuSheet } from '../screens/SessionMenuSheet'
import { SessionsScreen } from '../screens/SessionsScreen'
import { SettingsScreen } from '../screens/SettingsScreen'
import { WelcomeScreen } from '../screens/WelcomeScreen'
import { SessionScreen } from '../session/SessionScreen'
import { motion, radius, type Theme, useReducedMotion, useTheme } from '../theme'
import { TabBar } from './TabBar'
import type { RootParams, TabParams } from './types'

const Stack = createNativeStackNavigator<RootParams>()
const Tab = createBottomTabNavigator<TabParams>()

export function Navigation() {
  const theme = useTheme()
  const reducedMotion = useReducedMotion()
  const look = useMemo(() => navigationTheme(theme), [theme])
  const sheet: NativeStackNavigationOptions = {
    presentation: 'formSheet',
    animation: reducedMotion ? 'none' : 'slide_from_bottom',
    sheetAllowedDetents: 'fitToContents',
    sheetCornerRadius: radius.well,
    contentStyle: { backgroundColor: theme.colors.surface }
  }
  return (
    <NavigationContainer theme={look}>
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
        <Stack.Screen name="AddHost" component={AddHostScreen} />
        <Stack.Screen name="Connecting" component={ConnectingScreen} />
        <Stack.Screen name="Host" component={HostScreen} />
        <Stack.Screen name="EditHost" component={EditHostScreen} />
        <Stack.Screen name="Key" component={KeyScreen} />
        <Stack.Screen name="RemoveHost" component={RemoveHostSheet} options={sheet} />
        <Stack.Screen name="NewSession" component={NewSessionSheet} options={sheet} />
        <Stack.Screen name="SessionMenu" component={SessionMenuSheet} options={sheet} />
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
