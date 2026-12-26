import { buttonClass } from '../components/Button'
import { iconButtonClass } from '../components/IconButton'

/**
 * A page on the pane it is in (DESIGN.md 3).
 *
 * A pane already has its place on the plane and its tab strip, so a page inside
 * it draws no box of its own. Its bar
 * stands under the strip, and a line parts a list from its detail.
 */

/**
 * The row directly under a pane's tab strip that holds a page's own controls -
 * scope, filter, counts, refresh. As tall as the strip, so the two read as one
 * header in two rows.
 */
export const PAGE_BAR = 'flex min-h-strip shrink-0 items-center gap-3 px-3'

/**
 * A list beside its detail: the hairline between them is the list's right edge.
 * Only while both are shown - a lone list already has the pane's own edge there.
 */
export const PAGE_LIST_BESIDE = 'border-r border-border'

/** A square icon-only control: refresh on a bar, a row's hand-off. */
export const ICON_BUTTON = iconButtonClass('sm')

/** `Button`'s small size as a class, for a view that draws its own `<button>`. */
export const BUTTON_PRIMARY = buttonClass('main', 'sm')
export const BUTTON_SECONDARY = buttonClass('plain', 'sm')
