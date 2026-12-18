// Types for run.mjs, so what it reads of the process table can be tested from TypeScript.

import type { ProcessRow } from '../test-leftovers.mjs'

/** The processes `root` started, read from `table`, started no earlier than `since`. */
export function descendants(table: readonly ProcessRow[], root: number, since: number): number[]

/** Whether `version` lies in `range`. */
export function inRange(version: readonly number[], range: { min: readonly number[]; below: readonly number[] }): boolean
