import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { getDefaultConfig } from 'expo/metro-config'

const app = dirname(fileURLToPath(import.meta.url))
const config = getDefaultConfig(app)

config.watchFolders = [
  ...config.watchFolders,
  // The protocol's types, generated from the Rust that defines them.
  resolve(app, '../../crates/floti-protocol/generated'),
  // Floti's themes, marks and words, which the desktop draws with too. What is taken
  // from here imports nothing outside its own folder but the protocol's types and `marked`, which is the app's own.
  resolve(app, '../core/src/attention'),
  resolve(app, '../core/src/browser'),
  resolve(app, '../core/src/chat'),
  resolve(app, '../core/src/layout'),
  resolve(app, '../core/src/models'),
  resolve(app, '../core/src/speech'),
  resolve(app, '../core/src/terminals'),
  resolve(app, '../core/src/theme'),
  resolve(app, '../ui/src/components')
]

export default config
