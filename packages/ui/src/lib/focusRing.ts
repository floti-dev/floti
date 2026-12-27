/**
 * A panel and its body clip what overflows them, but only this far past their
 * edge: the page's focus ring is 2px wide at 2px offset, so a control that
 * fills the panel's width or sits at its top is drawn whole instead of cut off
 * at the edge. `overflow-clip` rather than `overflow-hidden`, because
 * `overflow-clip-margin` applies to it alone. The margin widens the clip's
 * rounded corners too, which leaves a terminal's square ground showing at an
 * island's bottom corners, so the body also takes `pane-body` (theme.css), a
 * clip of its own that keeps those corners round.
 */
export const FOCUS_RING_ROOM = '[overflow-clip-margin:4px]'
