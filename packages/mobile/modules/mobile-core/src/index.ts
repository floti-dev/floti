/**
 * `crates/mobile-core`, as uniffi-bindgen-react-native exposes it. The Rust
 * library is opened by name through `@ubjs/react-native`, whose import
 * installs the player the generated bindings call; their index starts them.
 */
import '@ubjs/react-native'

export * from './generated'
