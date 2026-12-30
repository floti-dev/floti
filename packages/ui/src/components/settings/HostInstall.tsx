import { useEffect, useRef, useState, type JSX, type ReactNode } from 'react'
import {
  classifyHostFailure,
  describeInstallFailure,
  describeUnsettledUpdate,
  hostSystem,
  type HostCheck,
  type HostCheckTarget,
  type HostSystem,
  type InstallOffer,
  type InstallOutcome,
  type HostTransport,
  type RemoteHost,
  type RemoteHostConnection,
  lineToTryByHand,
  flotiUpdateWorkingLine,
  transportFix
} from '@floti/core/types'
import { Button } from '../Button'
import { Facts } from '../Facts'
import { Action } from '../SettingsKit'

/** What Settings asks the desktop to check, install and cancel on a host's computer. */
export interface HostInstallActions {
  check: (target: HostCheckTarget) => Promise<HostCheck>
  /** Does what the check with `id` offered, for the host whose id is `host`. */
  install: (id: string, host: string) => Promise<InstallOutcome>
  /** Forgets an offer; for a `floti update` under way, stops waiting for it. */
  cancel: (id: string) => void
  /** Tells `listener` each line the `floti update` for offer `id` says; returns the stop. */
  progress?: (id: string, listener: (line: string) => void) => () => void
}

/** Another computer as Settings draws it. */
export interface SettingsHost {
  host: RemoteHost
  /** Where this device's link to it stands, or null while nothing has been heard. */
  connection: RemoteHostConnection | null
}

/** What a link that is not simply connected or retrying needs from the user. */
export function ConnectionDetail({ connection, host }: { connection: RemoteHostConnection; host: RemoteHost }): ReactNode {
  if (connection.state === 'connected') {
    if (connection.olderThan === undefined || connection.version === undefined) return null
    return (
      <p data-settings-host-older className="text-secondary text-fg-muted">
        <Facts facts={[`Installed ${connection.version}`, `Available ${connection.olderThan}`]} />
      </p>
    )
  }
  if (connection.state === 'keyChanged') {
    return (
      <p data-settings-host-key-changed className="text-secondary text-fg-muted">
        Verify the new key before removing and adding {host.name} again.
      </p>
    )
  }
  if (connection.state === 'failed') {
    const failure = failureOf(host, connection.lastLine)
    return (
      <div
        data-settings-host-failed={failure.kind}
        className="flex flex-col gap-1 text-secondary text-fg-muted"
      >
        <p data-settings-host-failure-title className="text-fg">
          {failure.title}.
        </p>
        <p>
          <span className="text-fg-subtle">{failure.saidBy}: </span>
          <span data-settings-host-last-line className="font-mono text-meta break-all text-fg select-text">
            {failure.line}
          </span>
        </p>
        <p data-settings-host-fix>{failure.fix}</p>
        <TryByHand host={host} />
      </div>
    )
  }
  if (connection.state === 'missing') {
    return (
      <div data-settings-host-missing className="text-secondary text-fg-muted">
        <p data-settings-host-last-line className="font-mono text-meta break-all text-fg select-text">
          {connection.lastLine}
        </p>
        <TryByHand host={host} />
      </div>
    )
  }
  if (connection.state === 'tooOld') {
    return (
      <p data-settings-host-too-old className="text-secondary text-fg-muted">
        Update host on {host.name} to connect.
      </p>
    )
  }
  if (connection.state === 'newer') {
    return (
      <p data-settings-host-newer className="text-secondary text-fg-muted">
        Update Floti on this PC to connect.
      </p>
    )
  }
  if (connection.state === 'startsAtSignIn') {
    return (
      <p data-settings-host-starts-at-sign-in className="text-secondary text-fg-muted">
        Starts at next sign-in on {host.name}
      </p>
    )
  }
  return null
}

/** Why a host's link cannot connect, said as the add-a-host dialog says it. */
export function failureOf(host: RemoteHost, lastLine: string): ReturnType<typeof classifyHostFailure> {
  return classifyHostFailure({ name: host.name, transport: host.transport, lastLine, step: 'connect' })
}

/**
 * The line to try by hand in a terminal, where ssh or the command can ask for
 * what it needs: the desktop never answers it, and changes nothing of ssh's setup.
 */
function TryByHand({ host }: { host: RemoteHost }): JSX.Element {
  return (
    <p className="mt-1">
      Try this in a terminal{' '}
      <span data-settings-host-try className="font-mono text-meta text-fg select-text">
        {lineToTryByHand(host)}
      </span>
    </p>
  )
}

// ---------------------------------------------------------------------------
// Checking a host's computer, and installing or updating floti there
// ---------------------------------------------------------------------------

type FlowStage =
  | { step: 'checking'; transport: HostTransport | null }
  | { step: 'offer'; id: string; host: string; offer: InstallOffer }
  | { step: 'working'; id: string; offer: InstallOffer; line: string | null }
  | { step: 'problem'; title: string; line: string | null; fix: string }
  /** A `floti update` that ended without the desktop seeing floti replaced; `install` offers an install instead. */
  | { step: 'notice'; title: string; line: string | null; fix: string; install: boolean }

interface InstallFlow {
  /** What to draw for where the flow stands, or null when it is not running. */
  panel: ReactNode
  /**
   * Checks `target`'s computer. With floti ready there it calls `done` with
   * nothing installed; otherwise it shows the offer and, on a yes, installs
   * for host `id` and calls `done` with the path it installed at. Either way
   * `done` is given that computer's OS and CPU.
   */
  start: (
    target: HostCheckTarget,
    host: RemoteHost,
    done: (outcome: { floti: string | undefined; system: HostSystem }) => void
  ) => void
}

/**
 * The check, the offer and the install, as one small state machine for a
 * host's row: nothing is copied to or run on that computer
 * until the offer's button is pressed, and Cancel forgets the offer.
 */
export function useInstallFlow(actions: HostInstallActions): InstallFlow {
  const [stage, setStage] = useState<FlowStage | null>(null)
  // The host the flow runs for, set as it starts.
  const [who, setWho] = useState<RemoteHost | null>(null)
  const name = who?.name ?? ''
  const live = useRef(true)
  useEffect(() => {
    live.current = true
    return () => {
      live.current = false
    }
  }, [])
  const done = useRef<(outcome: { floti: string | undefined; system: HostSystem }) => void>(() => undefined)
  const show = (next: FlowStage | null): void => {
    if (live.current) setStage(next)
  }
  // A floti update's steps, while it runs.
  const workingId = stage?.step === 'working' && stage.offer.how === 'flotiUpdate' ? stage.id : null
  useEffect(() => {
    if (workingId === null || actions.progress === undefined) return
    return actions.progress(workingId, (line) =>
      setStage((now) => (now?.step === 'working' && now.id === workingId ? { ...now, line } : now))
    )
  }, [workingId, actions])

  const checked = (check: HostCheck, host: RemoteHost): void => {
    const { name, id, transport } = host
    if (check.kind === 'ready') {
      show(null)
      done.current({ floti: check.floti, system: hostSystem(check.system) })
    } else if (check.kind === 'offer' && check.offer.how === 'flotiUpdate') {
      // floti update there: started at once, with no question first.
      begin(check.id, id, check.offer, name)
    } else if (check.kind === 'offer') {
      show({ step: 'offer', id: check.id, host: id, offer: check.offer })
    } else if (check.kind === 'newer') {
      show({
        step: 'problem',
        title: `Host ${check.found.version} needs a newer desktop app.`,
        line: null,
        fix: 'Update Floti on this PC.'
      })
    } else if (check.kind === 'noBuild') {
      show({
        step: 'problem',
        title: `Floti can’t run a host on ${check.system.label}.`,
        line: check.reason,
        fix: ''
      })
    } else {
      show({
        step: 'problem',
        title: `Couldn’t check ${name}.`,
        line: check.lastLine,
        fix: transportFix(transport)
      })
    }
  }

  const start: InstallFlow['start'] = (target, host, then) => {
    done.current = then
    setWho(host)
    show({ step: 'checking', transport: host.transport })
    actions.check(target).then(
      (check) => checked(check, host),
      (error: unknown) =>
        show({
          step: 'problem',
          title: `Couldn’t check ${host.name}.`,
          line: (error as Error).message,
          fix: 'Try again.'
        })
    )
  }

  const cancel = (): void => {
    if (stage?.step === 'offer') actions.cancel(stage.id)
    show(null)
  }

  const confirm = (): void => {
    if (stage?.step !== 'offer') return
    begin(stage.id, stage.host, stage.offer, name)
  }

  /** Does what the check with `id` offered for host `host`, named `hostName`, and shows it working. */
  function begin(id: string, host: string, offer: InstallOffer, hostName: string): void {
    show({ step: 'working', id, offer, line: null })
    actions.install(id, host).then(
      (outcome) => {
        if (outcome.ok === true) {
          show(null)
          done.current({ floti: outcome.floti, system: hostSystem(offer.system) })
          return
        }
        if (outcome.ok === null) {
          const words = describeUnsettledUpdate(outcome.ended, hostName)
          show({
            step: 'notice',
            title: words.title,
            line: outcome.lastLine,
            fix: words.fix,
            install: outcome.ended === 'upToDate'
          })
          return
        }
        const words = describeInstallFailure(outcome.step, hostName, offer.folder, {
          said: outcome.said,
          lastLine: outcome.lastLine,
          version: offer.version
        })
        show({ step: 'problem', title: words.title, line: outcome.lastLine, fix: words.fix })
      },
      (error: unknown) =>
        show({
          step: 'problem',
          title: `Couldn’t install on ${hostName}.`,
          line: (error as Error).message,
          fix: 'Try again.'
        })
    )
  }

  let panel: ReactNode = null
  if (stage?.step === 'checking') {
    panel = (
      <p data-settings-host-checking className="text-secondary text-fg-muted">
        Checking {name}…
      </p>
    )
  } else if (stage?.step === 'offer') {
    panel = <OfferPanel name={name} offer={stage.offer} onCancel={cancel} onConfirm={confirm} />
  } else if (stage?.step === 'working' && stage.offer.how === 'flotiUpdate') {
    const { id } = stage
    panel = (
      <div data-settings-host-working className="flex flex-col gap-1 text-secondary text-fg-muted">
        <p data-settings-host-working-first>{flotiUpdateWorkingLine(name, stage.offer)}</p>
        {stage.line !== null && (
          <p data-settings-host-working-line className="font-mono text-meta break-words text-fg select-text">
            {stage.line}
          </p>
        )}
        <div className="mt-1 flex gap-2">
          <Action data-settings-host-stop-waiting onClick={() => actions.cancel(id)}>
            Stop waiting
          </Action>
        </div>
      </div>
    )
  } else if (stage?.step === 'working') {
    panel = (
      <p data-settings-host-working className="text-secondary text-fg-muted">
        {stage.offer.action === 'install' ? 'Installing on' : 'Updating'} {name}…
      </p>
    )
  } else if (stage?.step === 'notice') {
    panel = (
      <div
        role="status"
        data-settings-host-notice
        className="flex flex-col gap-1 rounded-field bg-fill-faint p-3"
      >
        <p className="text-body text-fg">{stage.title}</p>
        {stage.line !== null && stage.line !== '' && (
          <p data-settings-host-notice-line className="font-mono text-meta break-words text-fg select-text">
            {stage.line}
          </p>
        )}
        <p className="text-secondary text-fg-muted">{stage.fix}</p>
        <div className="mt-1 flex gap-2">
          <Action data-settings-host-notice-back onClick={() => show(null)}>
            Back
          </Action>
          {stage.install && who !== null && (
            <Action
              primary
              data-settings-host-install-instead
              onClick={() => start({ host: who.id, install: true }, who, done.current)}
            >
              Install this version
            </Action>
          )}
        </div>
      </div>
    )
  } else if (stage?.step === 'problem') {
    panel = (
      <div
        role="alert"
        data-settings-host-problem
        className="flex flex-col gap-1 rounded-field bg-fill-faint p-3"
      >
        <p className="text-body text-danger">{stage.title}</p>
        {stage.line !== null && stage.line !== '' && (
          <p data-settings-host-problem-line className="font-mono text-meta break-words text-fg select-text">
            {stage.line}
          </p>
        )}
        {stage.fix !== '' && <p className="text-secondary text-fg-muted">{stage.fix}</p>}
        <div className="mt-1 flex gap-2">
          <Action data-settings-host-problem-back onClick={() => show(null)}>
            Back
          </Action>
        </div>
      </div>
    )
  }
  return { panel, start }
}

const sessionsWord = (n: number): string => `${String(n)} ${n === 1 ? 'session' : 'sessions'}`

/** The offer's button: what it installs or updates, and how many sessions an update ends. */
export function installButtonLabel(name: string, offer: InstallOffer): string {
  const { action, sessions } = offer
  if (action === 'install') return `Install on ${name}`
  return sessions !== null && sessions > 0
    ? `Update host and end ${sessionsWord(sessions)} on ${name}`
    : `Update host on ${name}`
}

/** The offer's question: `Install host on build-box?`. */
export function installQuestion(name: string, offer: InstallOffer): string {
  return offer.action === 'update' ? `Update host on ${name}?` : `Install host on ${name}?`
}

/**
 * What installing or updating floti on a host's computer would do, and where,
 * before anything is done: the row's offer and the add-a-host dialog's install
 * screen both say it this way.
 */
export function OfferDetails({ name, offer }: { name: string; offer: InstallOffer }): JSX.Element {
  const { system, found, action, how, version, folder, sessions } = offer
  const update = action === 'update'
  // Its channel's newest where the host there said it, else not known until it runs.
  const available = how === 'flotiUpdate' ? (offer.updatesTo ?? 'Newest version') : version
  return (
    <>
      <p className="text-secondary text-fg-muted">Installs for your account on {name}.</p>
      {update && !offer.talks && <p className="text-secondary text-warn">Update required to connect</p>}
      <div className="flex flex-wrap gap-x-3 gap-y-1 font-mono text-meta text-fg-muted">
        <span className="text-fg">{name}</span>
        <span data-settings-host-offer-system>{system.label}</span>
        <span data-settings-host-offer-found>
          {found === null
            ? 'Host missing'
            : `Installed ${found.version}`}
        </span>
        <span data-settings-host-offer-available>Available {available}</span>
      </div>
      <p className="text-meta text-fg-muted">Changes on {name}</p>
      {how === 'flotiUpdate' ? (
        <FlotiUpdateSteps name={name} via={offer.via ?? 'login'} sessions={sessions} />
      ) : (
        <ul data-settings-host-offer-steps className="list-disc pl-4 text-secondary text-fg">
          {update && (
            <li>
              {sessions === 0
                ? 'Stops the host'
                : sessions === null
                  ? `Stops the host. Ends sessions on ${name}.`
                  : `Stops the host and ends ${sessionsWord(sessions)}`}
            </li>
          )}
          <li>
            {how === 'copy'
              ? `Copies and verifies ${version} from this PC`
              : `Downloads and verifies ${version} for ${system.label}`}
          </li>
          <li>
            Installs in <span className="font-mono">{folder}</span>
          </li>
          <li>
            {system.os === 'windows'
              ? 'Starts the host and adds its folder to Path if needed'
              : 'Starts now and at sign-in, updating PATH in your shell startup file if needed'}
          </li>
        </ul>
      )}
    </>
  )
}

/**
 * What a `floti update` there does, in order: how it is asked, what it
 * fetches and checks, what becomes of the sessions, and the desktop app.
 */
function FlotiUpdateSteps({
  name,
  via,
  sessions
}: {
  name: string
  via: 'connection' | 'login'
  sessions: number | null
}): JSX.Element {
  return (
    <ul data-settings-host-offer-steps className="list-disc pl-4 text-secondary text-fg">
      <li>Downloads and verifies the update on {name}</li>
      <li data-settings-host-offer-sessions>
        {sessions === null
          ? 'Restarting may end sessions'
          : sessions === 0
            ? 'Restarts the host'
            : `Restarting ends ${sessionsWord(sessions)}`}
      </li>
      <li data-settings-host-offer-app>
        {via === 'connection'
          ? `An older Floti desktop on ${name} will close and update`
          : 'Updates the host only'}
      </li>
    </ul>
  )
}

/** A host row's offer, with its Cancel and its button. */
function OfferPanel({
  name,
  offer,
  onCancel,
  onConfirm
}: {
  name: string
  offer: InstallOffer
  onCancel: () => void
  onConfirm: () => void
}): JSX.Element {
  return (
    <div
      data-settings-host-offer={offer.action}
      className="flex flex-col gap-2 rounded-field bg-fill-faint p-3"
    >
      <p className="text-body text-fg">{installQuestion(name, offer)}</p>
      <OfferDetails name={name} offer={offer} />
      <div className="mt-1 flex gap-2">
        <Button kind="quiet" data-settings-host-offer-cancel onClick={onCancel}>
          Cancel
        </Button>
        <Action primary data-settings-host-install onClick={onConfirm}>
          {installButtonLabel(name, offer)}
        </Action>
      </div>
    </div>
  )
}
