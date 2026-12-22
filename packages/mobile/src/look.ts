import { StyleSheet } from 'react-native'

/** What to say of an error, or of why something ended. The core's have a tag and fields, and no words of their own. */
export function reasonOf(error: unknown): string {
  if (typeof error === 'object' && error !== null && 'tag' in error) {
    return 'inner' in error ? `${String(error.tag)} ${JSON.stringify(error.inner)}` : String(error.tag)
  }
  return error instanceof Error ? error.message : String(error)
}

export const LIGHT = { ground: '#ffffff', text: '#1a1a1a', muted: '#6b6b6b', line: '#dddddd' }
export const DARK = { ground: '#161616', text: '#ededed', muted: '#9a9a9a', line: '#333333' }

export type Colors = typeof LIGHT

export const styles = StyleSheet.create({
  page: { padding: 16, paddingTop: 56, gap: 12 },
  title: { fontSize: 22, fontWeight: '500' },
  mono: { fontFamily: 'monospace', fontSize: 12 },
  field: { borderWidth: StyleSheet.hairlineWidth, borderRadius: 8, paddingHorizontal: 12, paddingVertical: 10 },
  button: { borderWidth: StyleSheet.hairlineWidth, borderRadius: 8, padding: 12, alignItems: 'center' },
  row: { borderWidth: StyleSheet.hairlineWidth, borderRadius: 8, padding: 12, gap: 4 }
})
