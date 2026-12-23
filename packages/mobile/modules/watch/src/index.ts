import { type NativeModule, requireOptionalNativeModule } from 'expo'

/** How the phone stands to notifications, as its own module says it. */
export interface Allowed {
  readonly on: boolean
  /** The system shows the app's notifications. */
  readonly notifications: boolean
  /** The system lets the app go on in the background as it needs. */
  readonly unrestricted: boolean
}

/** What notifies while the app is behind. It runs without JavaScript, and so keeps what it needs itself. */
export interface Watch {
  allowed(): Allowed
  /** Turns it on with `plan`, or gives it another. */
  watch(plan: string): Promise<void>
  /** Turns it off, and deletes what it kept. */
  off(): Promise<void>
  /** Asks the user whether the app may notify, where the system still asks. */
  askToNotify(): Promise<void>
  /** Asks the user whether the app may go on in the background, in the system's own dialog. */
  askToRun(): void
  /** Opens the system's page of the app's notifications. */
  openNotifications(): void
  seen(host: string, session: number): void
}

declare class FlotiWatch extends NativeModule<{ changed: () => void }> {}

/** Android's service that notifies while the app is behind. Null on an iPhone. */
export const watch = requireOptionalNativeModule<FlotiWatch & Watch>('FlotiWatch')
