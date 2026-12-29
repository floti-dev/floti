/**
 * `@floti/core/chat`: a session's chat without its drawing, for the desktop's
 * window. It reaches no file, and imports no React, React Native or Electron,
 * so its values are safe in a browser bundle. It is an entry of its own, as
 * its Markdown brings a parser that `./types` does not.
 */
export * from './answering'
export * from './box'
export * from './changed'
export * from './clip'
export * from './columns'
export * from './commands'
export * from './conversation'
export * from './diff'
export * from './host'
export * from './limited'
export * from './links'
export * from './loader'
export * from './markdown'
export * from './noteLinks'
export * from './opening'
export * from './outbox'
export * from './paths'
export * from './pictures'
export * from './preparing'
export * from './prompt'
export * from './reveal'
export * from './rows'
export * from './stop'
export * from './store'
export * from './summary'
export * from './using'
export * from './work'
export type { ChangedFile, ChangedFiles, FileEdit, FileEditsPage, PluginLink, PluginLinks, RecordedEdit, SessionPrompt, TodoItem } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
