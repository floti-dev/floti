import { AndroidConfig, withAndroidManifest, withGradleProperties } from 'expo/config-plugins'

const REPORTS = 'com.google.android.datatransport.runtime.backends.TransportBackendDiscovery'

/**
 * Keeps of expo-camera's readers the one for codes, and has it tell nobody:
 * the library that reads them, which works offline, would send Google how it
 * is used through this service.
 */
export default function withScanner(config) {
  const reads = withGradleProperties(config, (gradle) => {
    const key = 'expo.camera.document-scanner-enabled'
    gradle.modResults = gradle.modResults.filter((each) => each.type !== 'property' || each.key !== key)
    gradle.modResults.push({ type: 'property', key, value: 'false' })
    return gradle
  })
  return withAndroidManifest(reads, (app) => {
    app.modResults = AndroidConfig.Manifest.ensureToolsAvailable(app.modResults)
    const application = AndroidConfig.Manifest.getMainApplicationOrThrow(app.modResults)
    const others = (application.service ?? []).filter(({ $ }) => $['android:name'] !== REPORTS)
    application.service = [...others, { $: { 'android:name': REPORTS, 'tools:node': 'remove' } }]
    return app
  })
}
