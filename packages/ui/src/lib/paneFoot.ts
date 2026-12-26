/**
 * The status line along the foot of a file, a note or an artifact, and the
 * small buttons in it. A bar 26px tall has no room for `Button`'s sizes; a
 * button there answers the pointer the same way (DESIGN.md 4).
 */
export const PANE_FOOT =
  'flex h-[26px] shrink-0 items-center border-t border-border px-3 text-meta text-fg-subtle tabular-nums'

export const FOOT_BUTTON = [
  'flex h-5 shrink-0 items-center gap-1 rounded-small px-1.5 text-meta text-fg-subtle tabular-nums transition-colors',
  'hover:bg-fill-faint hover:text-fg active:bg-fill',
  'aria-pressed:bg-chosen aria-pressed:text-fg aria-pressed:hover:bg-chosen-hover',
  'aria-expanded:bg-fill aria-expanded:text-fg'
].join(' ')
