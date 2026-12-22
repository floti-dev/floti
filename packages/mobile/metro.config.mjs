import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { getDefaultConfig } from 'expo/metro-config'

const app = dirname(fileURLToPath(import.meta.url))
const config = getDefaultConfig(app)

// The protocol's types, generated from the Rust that defines them.
config.watchFolders = [...config.watchFolders, resolve(app, '../../crates/floti-protocol/generated')]

export default config
