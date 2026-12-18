// Types for run.mjs, so what it reads of the process table can be tested from TypeScript.

import type { ProcessRow } from '../test-leftovers.mjs'

/**
 * The processes `root` started, read from `table`: by parent, started no
 * earlier than `since`, or in the process group `root` led (`groups`, by pid).
 */
export function descendants(
  table: readonly ProcessRow[],
  root: number,
  since: number,
  groups?: ReadonlyMap<number, number>
): number[]

/** Each process's group from `ps -A -o pid=,pgid=` output, by pid. */
export function parseGroups(text: string): Map<number, number>

/** Whether `version` lies in `range`. */
export function inRange(version: readonly number[], range: { min: readonly number[]; below: readonly number[] }): boolean
