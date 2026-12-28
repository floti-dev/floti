import type { ModelUse } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'

/** How full a context is, as it is said, and how much that matters. */
export interface ContextFacts {
  /** "Context 62%", or "Context 84k" where the size of its window is not known. */
  readonly says: string
  readonly tone: 'quiet' | 'warn' | 'danger'
}

/** From this share of its window on, a context is nearly full. */
const WARN = 0.8
/** From this one on, it is about to be compacted. */
const DANGER = 0.9

/** An id as Claude's makers write it, whoever serves the model: its family, then its version. */
const CLAUDE = /^(?:.*[./])?claude-([a-z]+)-(\d+)(?:-(\d{1,2}))?(?:[-@]\d{8})?(?:-v\d.*)?(?:\[1m\])?$/i

/** A model as people call it: "Opus 5.6". One of another maker is called by its id. */
export function modelName(id: string): string {
  const [, family, major, minor] = CLAUDE.exec(id) ?? []
  if (family === undefined || major === undefined) return id
  return `${family.charAt(0).toUpperCase()}${family.slice(1).toLowerCase()} ${major}${minor === undefined ? '' : `.${minor}`}`
}

/** What is said of how full the context is, or null where that is not known. */
export function contextFacts(use: ModelUse | null): ContextFacts | null {
  const context = use?.context
  if (context === undefined) return null
  const { tokens, window } = context
  if (window === undefined || window <= 0) return { says: `Context ${inThousands(tokens)}`, tone: 'quiet' }
  const share = Math.min(1, tokens / window)
  return { says: `Context ${String(Math.round(share * 100))}%`, tone: share >= DANGER ? 'danger' : share >= WARN ? 'warn' : 'quiet' }
}

function inThousands(tokens: number): string {
  if (tokens < 1_000) return String(tokens)
  // What would round to 1000k is a million.
  return tokens < 999_500 ? `${String(Math.round(tokens / 1_000))}k` : `${String(Math.round(tokens / 100_000) / 10)}M`
}

export const sameUse = (a: ModelUse | null, b: ModelUse | null): boolean =>
  a?.model === b?.model && a?.context?.tokens === b?.context?.tokens && a?.context?.window === b?.context?.window
