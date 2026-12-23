// Types for dragon-art.mjs, so the cutting of the app icon can be tested from TypeScript.

export type Point = number[]
/** Two points for a line, four for a cubic. */
export type Segment = Point[]
export type Outline = Segment[]
/** A part of the mark's artboard: `[x, y, side]`. */
export type IconWindow = readonly [number, number, number]

export const GROUND: string
export const DRAGON: string
export const EYE: string
export const SQUARE_WINDOW: IconWindow
export const CIRCLE_WINDOW: IconWindow
export function outlines(d: string): Outline[]
export function clip(outline: Outline, axis: 0 | 1, edge: number, keep: 1 | -1): Outline[]
export function cutDragon(mark: string, bottom: number): { body: string; eye: string }
export function squareIcon(mark: string, window?: IconWindow): string
export function circleIcon(mark: string, window?: IconWindow): string
export function bareDragon(mark: string, window: IconWindow, alone?: boolean): string
