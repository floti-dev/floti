import { control, space, type Theme } from '../theme/tokens'

/** How far over the bar the list begins to fade, in dp, and over how much it does. */
export const FOOT_FADE = { above: space.lg, over: 32 } as const

/** What is left free under the bar, over the `bottom` that the phone keeps for its own. */
export const underBar = (bottom: number): number => Math.max(space.lg, bottom + space.xs)

/** All that the tabs' foot covers of a page, from where its list begins to fade. A list ends with as much. */
export const tabFoot = (bottom: number): number => FOOT_FADE.above + control.bar + underBar(bottom)

/** What floats over a page. */
export const floating = ({ colors, shadow }: Theme) =>
  ({ borderWidth: 1, borderColor: colors.border, backgroundColor: colors.surfaceRaised, boxShadow: [shadow] }) as const
