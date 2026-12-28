import { useState } from 'react'
import { Platform, StyleSheet } from 'react-native'
import { type PluginPageProps, PluginPageView } from '../../modules/plugin-page/src'
import { OwnSwipe } from '../components/OwnSwipe'
import { SIDEWAYS } from './runtime.generated'

type WebPageProps = Omit<PluginPageProps, 'page' | 'style'> & { page: Omit<PluginPageProps['page'], 'sideways'> }

/** A plugin's or an artifact's page, which keeps a drag that moves something in it and leaves any other to the pages beside it. */
export function WebPage({ page: given, ...props }: WebPageProps) {
  const [page] = useState({ ...given, sideways: SIDEWAYS })
  const view = <PluginPageView {...props} style={StyleSheet.absoluteFill} page={page} />
  // An iPhone's web view settles it with the pages itself.
  return Platform.OS === 'android' ? <OwnSwipe>{view}</OwnSwipe> : view
}
