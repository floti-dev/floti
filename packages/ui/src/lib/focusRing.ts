/**
 * A panel and its body clip what overflows them, but only this far past their
 * edge: the page's focus ring is 2px wide at 2px offset, so a control that
 * fills the panel's width or sits at its top is drawn whole instead of cut off
 * at the edge. `overflow-clip` rather than `overflow-hidden`, because
 * `overflow-clip-margin` applies to it alone. The margin widens the clip's
 * rounded corners too, which leaves a square ground showing at a card's corners:
 * so the header at its top is round itself, and the body also takes `pane-body`
 * (theme.css), a clip of its own that keeps the bottom ones round.
 */
export const FOCUS_RING_ROOM = '[overflow-clip-margin:4px]'
