import { type NativeModule, requireOptionalNativeModule } from 'expo'

/** How the phone stands to notifications, as its own module says it. */
export interface PushState {
  readonly on: boolean
  /** The system shows the app's notifications. */
  readonly notifications: boolean
  /**
   * Whether messages can come to the phone. `notSetUp`: the build names no push service, or may not use Apple's.
   * `noPlayServices`: the phone has no Google Play services. `unreachable`: Google or Apple could not be asked for
   * the phone's address.
   */
  readonly push: 'ready' | 'notSetUp' | 'noPlayServices' | 'unreachable'
}

/** Where a host sends the phone's messages, and the key it seals them for. */
export interface Registration {
  readonly kind: string
  readonly value: string
  readonly key: Uint8Array
}

/** What shows the hosts' messages and carries what is answered there. It runs without JavaScript, and so keeps what it needs itself. */
export interface Push {
  state(): PushState
  /** Turns it on with `plan`, or gives it another. */
  use(plan: string): Promise<void>
  /** Turns it off, and deletes what it kept. */
  off(): Promise<void>
  /** Null with the switch off, and until the phone has an address. */
  registration(): Promise<Registration | null>
  /** Asks for the phone's address again, after it could not be reached. */
  again(): void
  /** Asks the user whether the app may notify, where the system still asks. */
  askToNotify(): Promise<void>
  /** Opens the system's page of the app's notifications. */
  openNotifications(): void
  /** The user has the session on the screen. */
  seen(host: string, session: number): void
  /** The user left its page. */
  left(host: string, session: number): void
  /** Takes down the host's notifications but of these sessions, by what each says. */
  stand(host: string, needsYou: number[], finished: number[]): void
  /** A reply to the session that did not get there, or null. It is kept until it is dropped. */
  unsent(host: string, session: number): Promise<string | null>
  drop(host: string, session: number, text: string): Promise<void>
  /** On an iPhone, the link of a notification that was tapped, once. Android opens it as any other link. */
  tapped?(): string | null
}

/** `changed`: the state, the registration or an unsent reply may be another. `opened`: `tapped` has a link. */
declare class FlotiPush extends NativeModule<{ changed: () => void; opened: () => void }> {}

/** The phone's notifications. Null in a build without them. */
export const push = requireOptionalNativeModule<FlotiPush & Push>('FlotiPush')
