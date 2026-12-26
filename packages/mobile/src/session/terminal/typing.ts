import { terminalAutocorrect, terminalKeys } from '../../native/storage'
import { Cell } from '../../runtime/store'
import type { Store } from '../../runtime/types'
import { type Arrangement, AS_IT_COMES } from './bar'

const keys = new Cell<Arrangement>(AS_IT_COMES)
const corrects = new Cell(false)
let read: Promise<unknown> | null = null

const failed = (error: unknown) => console.warn('Failed keeping how terminals are typed in:', error)

/** Reads what the user chose, once. A choice made meanwhile stands. */
export function readTyping(): void {
  read ??= Promise.all([
    terminalKeys.load().then((kept) => {
      if (kept && keys.get() === AS_IT_COMES) keys.set(kept)
    }),
    terminalAutocorrect.load().then((kept) => {
      if (kept) corrects.set(true)
    })
  ]).catch((error: unknown) => console.warn('Failed reading how terminals are typed in:', error))
}

/** The user's keys over the keyboard, for every terminal. */
export const barKeys: Store<Arrangement> = keys

export function arrange(next: Arrangement): void {
  keys.set(next)
  terminalKeys.save(next).catch(failed)
}

/** Whether the keyboard corrects what is typed in a terminal. */
export const autocorrects: Store<boolean> = corrects

export function setAutocorrect(on: boolean): void {
  corrects.set(on)
  terminalAutocorrect.save(on).catch(failed)
}
