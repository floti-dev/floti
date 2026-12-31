import { useEffect, useRef, useState, type JSX, type ReactNode } from "react";
import type {
  LaunchedAs,
  LiveSession,
  PermissionMode,
  SessionPort,
  SessionProcess,
  SessionRecord,
  SessionResources,
} from "@floti/core";
import { localModelName, sessionLabel, type LocalModel } from "@floti/core/types";
import { cn } from "../lib/cn";
import { showInFileManager } from "../lib/platform";
import { SESSION_STATE_LABEL, type SessionState } from "../lib/sessionstate";
import { formatAge, formatMoment } from "../lib/time";
import { AgentTag } from "./AgentTag";
import { Button } from "./Button";
import { Chip } from "./Chip";
import { Facts } from "./Facts";
import { IconButton } from "./IconButton";
import { agentCliName, BranchIcon, CloseIcon, GlobeIcon, PlugIcon, TerminalIcon } from "./icons";
import { Overlay } from "./Overlay";
import { StateMark } from "./StateMark";

/*
 * What a session was launched as, what runs under it and which ports it
 * listens on. The processes are those of the terminal Floti started, so of a
 * session that runs outside Floti there is only what its program recorded.
 *
 * "Could not look" and "nothing there" are never merged: a list that could not
 * be read says Unknown.
 */

/** How often the processes are read again while this is open. See `resources.ts`. */
const PASS_SECONDS = 4;

/** What opens a port of a session on another computer: it is forwarded to this one first. */
export interface SessionPortForwards {
  /** Each port that is forwarded now, with its number on this computer. */
  forwarded: ReadonlyMap<number, number>;
  /** Why the last one did not open, or null. */
  problem: string | null;
  onOpen: (port: number) => void;
}

export interface SessionDetailsProps {
  /** The session as Floti has it. Null for one that runs outside Floti. */
  record: SessionRecord | null;
  /** The session as its program recorded it on this computer, or null while it has not. */
  live: LiveSession | null;
  state: SessionState;
  /** What it needs the user for, or its error, in words. */
  status?: string | null | undefined;
  /** The computer it runs on, while that is not the only one. */
  computer?: string | null | undefined;
  /** The computer's profiles by their ids. */
  profileNames?: ReadonlyMap<number, string> | undefined;
  /** What it is holding, or null where that could not be read. */
  resources: SessionResources | null;
  /** The local models of its computer, for the name of the one it was launched with. */
  localModels?: readonly LocalModel[] | undefined;
  forwards?: SessionPortForwards | undefined;
  /** Shows a background session in a panel. Rejects with a sentence. */
  onOpenBackground?: ((session: LiveSession) => Promise<void>) | undefined;
  /** Ends a background session as its program does. Rejects with a sentence. */
  onStopBackground?: ((session: LiveSession) => Promise<void>) | undefined;
  /** Shows a folder in the file manager. Absent for another computer's. */
  onReveal?: ((path: string) => void) | undefined;
  onDismiss: () => void;
}

const MACHINE = "font-mono text-meta text-fg-muted";

/** A session's name where Floti has none for it. */
function nameOf(live: LiveSession): string {
  if (live.name !== null) return live.name;
  // Its pid is its program's shared server, the same on every one of them.
  return live.sharedProcess ? `${agentCliName(live.backend)} session` : `pid ${String(live.pid)}`;
}

/** The agent a session was started as. A record that says none has none. */
function roleOf(record: SessionRecord | null): string | undefined {
  return record?.agent == null || record.agent === "" ? undefined : record.agent;
}

/** A session's details, over the window. */
export function SessionDetails(props: SessionDetailsProps): JSX.Element {
  const { record, live, state, status = null, computer = null, profileNames, resources, forwards, localModels } = props;
  const { onOpenBackground, onStopBackground, onReveal, onDismiss } = props;
  const name = record !== null ? sessionLabel(record) : live === null ? "Session" : nameOf(live);
  const role = roleOf(record);
  const cwd = record?.cwd ?? live?.cwd ?? null;
  const recorded = record === null ? NaN : Date.parse(record.startedAt);
  const startedAt = Number.isNaN(recorded) ? (live?.startedAtMs ?? null) : recorded;
  // The facts have the keyboard, so the arrow keys scroll them and no button has a ring before Tab is pressed.
  const bodyRef = useRef<HTMLDivElement>(null);
  useEffect(() => bodyRef.current?.focus(), []);
  const branch = record?.branch ?? null;
  const conversation = record?.claudeSessionId ?? live?.claudeSessionId ?? null;
  const background = record === null ? (live?.background ?? null) : null;
  return (
    <Overlay aria-label={`Details of ${name}`} data-session-details className="max-w-[640px]" onDismiss={onDismiss}>
      <header className="flex min-h-[50px] shrink-0 items-center gap-2.5 border-b border-border py-2 pr-2.5 pl-4">
        <StateMark state={state} size={14} />
        <h2 className="min-w-0 truncate text-title text-fg">{name}</h2>
        {role !== undefined && <AgentTag name={role} />}
        <Facts
          facts={[SESSION_STATE_LABEL[state], status, record === null && background === null ? "outside Floti" : null, background === null ? null : BACKGROUND_LABEL, computer]}
          className="flex-1 text-secondary text-fg-muted"
        />
        {live !== null && background !== null && (
          <BackgroundActions session={live} onOpen={onOpenBackground} onStop={onStopBackground} />
        )}
        <IconButton label="Close" size="sm" onClick={onDismiss}>
          <CloseIcon width={14} height={14} />
        </IconButton>
      </header>
      <div ref={bodyRef} tabIndex={-1} data-details-body className="flex min-h-0 flex-col gap-5 overflow-y-auto px-4 py-4">
        <FactGrid>
          {record?.title !== undefined && record.title !== name && (
            <Fact label="Title">
              <span className="text-secondary text-fg-muted">{record.title}</span>
            </Fact>
          )}
          <Fact label="Folder">
            {cwd === null ? (
              <Unknown>{live?.detailsPending === true ? "not recorded until its first message" : "not recorded"}</Unknown>
            ) : onReveal === undefined ? (
              <span title={cwd} className={cn(MACHINE, "truncate")}>
                {cwd}
              </span>
            ) : (
              <button
                type="button"
                onClick={() => onReveal(cwd)}
                title={showInFileManager()}
                className={cn(MACHINE, "min-w-0 truncate rounded-small text-left transition-colors hover:text-fg")}
              >
                {cwd}
              </button>
            )}
          </Fact>
          {branch !== null && (
            <Fact label="Branch">
              <span className={cn(MACHINE, "flex min-w-0 items-center gap-1.5")}>
                <BranchIcon width={11} height={11} className="shrink-0 text-fg-subtle" />
                <span className="truncate">{branch}</span>
              </span>
            </Fact>
          )}
          {live !== null && (
            <Fact label="Process">
              <span className={cn(MACHINE, "tabular-nums")}>
                {live.sharedProcess ? `${String(live.pid)} (${agentCliName(live.backend)}'s shared server)` : String(live.pid)}
              </span>
            </Fact>
          )}
          <Fact label="Started">
            {startedAt === null ? (
              <Unknown>not recorded</Unknown>
            ) : (
              <span title={formatMoment(startedAt)} className="text-secondary text-fg-muted">
                {formatAge(startedAt) === "now" ? "just now" : `${formatAge(startedAt)} ago`}
              </span>
            )}
          </Fact>
          {live?.version != null && (
            <Fact label={agentCliName(live.backend)}>
              <span className={MACHINE}>{live.version}</span>
            </Fact>
          )}
          {conversation !== null && (
            <Fact label="Conversation">
              <span className={cn(MACHINE, "truncate select-text")}>{conversation}</span>
            </Fact>
          )}
        </FactGrid>
        {record?.launchedAs !== undefined && (
          <Group label="Launch">
            <LaunchedAsList record={record} launched={record.launchedAs} profileNames={profileNames} localModels={localModels} />
          </Group>
        )}
        {record?.status === "running" && (
          <>
            <Ports resources={resources} forwards={forwards} />
            <Tree resources={resources} />
          </>
        )}
        {record !== null && record.argv.length > 0 && (
          <Group label="Command line">
            <pre className="rounded-field bg-fill-faint px-3 py-2.5 font-mono text-code wrap-anywhere whitespace-pre-wrap text-fg-muted select-text">
              {record.argv.join(" ")}
            </pre>
          </Group>
        )}
      </div>
    </Overlay>
  );
}

/** What a background session is called wherever it is listed. */
const BACKGROUND_LABEL = "Background";

/**
 * A background session's two actions: Open shows it in a panel here through its
 * agent's own attach, and Stop ends it through its agent's own stop. Each
 * says it is working while it runs, and a failure stays under the buttons in
 * the agent's or the host's own words until the next press.
 */
function BackgroundActions({
  session,
  onOpen,
  onStop,
}: {
  session: LiveSession;
  onOpen?: ((session: LiveSession) => Promise<void>) | undefined;
  onStop?: ((session: LiveSession) => Promise<void>) | undefined;
}): JSX.Element | null {
  const [busy, setBusy] = useState<"open" | "stop" | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  if (onOpen === undefined && onStop === undefined) return null;
  const run = (
    which: "open" | "stop",
    action: (session: LiveSession) => Promise<void>,
  ): void => {
    setBusy(which);
    setProblem(null);
    action(session).then(
      () => setBusy(null),
      (error: unknown) => {
        setBusy(null);
        setProblem(error instanceof Error ? error.message : String(error));
      },
    );
  };
  const name = nameOf(session);
  return (
    <span data-background-actions className="flex shrink-0 flex-col items-end gap-1">
      <span className="flex items-center gap-2">
        {onOpen !== undefined && (
          <Button
            size="sm"
            kind="quiet"
            data-background-open
            aria-label={`Open ${name}`}
            disabled={busy !== null}
            onClick={() => run("open", onOpen)}
          >
            <TerminalIcon width={14} height={14} />
            {busy === "open" ? "Opening…" : "Open"}
          </Button>
        )}
        {onStop !== undefined && (
          <Button
            size="sm"
            kind="quiet-danger"
            data-background-stop
            aria-label={`Stop ${name}`}
            disabled={busy !== null}
            onClick={() => run("stop", onStop)}
          >
            {busy === "stop" ? "Stopping…" : "Stop"}
          </Button>
        )}
      </span>
      {problem !== null && (
        <span
          role="alert"
          data-background-problem
          className="max-w-[320px] text-right text-meta text-danger"
        >
          {problem}
        </span>
      )}
    </span>
  );
}

/** What each permission mode is called, as the launchers' pickers call it. */
const PERMISSION_WORDS: Record<PermissionMode, string> = {
  manual: "Ask first",
  plan: "Plan",
  acceptEdits: "Accept edits",
  auto: "Auto",
  dontAsk: "Don’t ask",
  bypassPermissions: "Bypass permissions",
};

/**
 * What a session was launched with (M15): its agent and the file it was
 * composed from as it was then, its profile, model and effort, permissions,
 * tool families and rules, and the worktree it works in.
 */
function LaunchedAsList({
  record,
  launched,
  profileNames,
  localModels,
}: {
  record: SessionRecord;
  launched: LaunchedAs;
  profileNames: ReadonlyMap<number, string> | undefined;
  localModels: readonly LocalModel[] | undefined;
}): JSX.Element {
  const agent = roleOf(record);
  const startedAt = Date.parse(record.startedAt);
  const at = Number.isNaN(startedAt)
    ? null
    : new Date(startedAt).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
  const profileId = record.profileId ?? null;
  const profile =
    profileId === null ? "none" : (profileNames?.get(profileId) ?? "a deleted profile");
  const rules = [
    launched.tools.join(", "),
    launched.allowedTools.length > 0 ? `allowed ${launched.allowedTools.join(", ")}` : "",
    launched.disallowedTools.length > 0 ? `disallowed ${launched.disallowedTools.join(", ")}` : "",
  ].filter((part) => part !== "");
  const rows: [string, ReactNode, boolean][] = [
    [
      "Role",
      agent === undefined ? (
        "none"
      ) : (
        <>
          {agent}
          {launched.agentFile !== null && (
            <>
              , from <span className="font-mono">{launched.agentFile}</span>
              {at !== null && ` as it was at ${at}`}
            </>
          )}
        </>
      ),
      false,
    ],
    ["Profile", profile, false],
    ["Model", launched.model === null ? "default" : localModelName(launched.model, localModels), true],
    ["Effort", launched.effort ?? "default", true],
    [
      "Permissions",
      record.permissionMode === undefined ? "Default" : PERMISSION_WORDS[record.permissionMode],
      false,
    ],
    ["Tools", rules.length === 0 ? "none" : rules.join(", "), true],
    ["Worktree", launched.worktree ? "a worktree Floti made for it" : "none", false],
  ];
  return (
    <dl data-launched-as className="grid grid-cols-[130px_minmax(0,1fr)] gap-x-3 gap-y-1 text-secondary">
      {rows.map(([label, value, mono]) => (
        <div key={label} className="contents">
          <dt className="text-fg-subtle">{label}</dt>
          <dd
            data-launched={label}
            className={cn("min-w-0 wrap-anywhere text-fg", mono && "font-mono text-code")}
          >
            {value}
          </dd>
        </div>
      ))}
    </dl>
  );
}

function FactGrid({ children }: { children: ReactNode }): JSX.Element {
  return (
    // The container is the wrapper and the query is on the grid inside it: an
    // element cannot query the container it declares, which is the mistake this
    // shape exists to avoid repeating.
    <div className="@container/facts min-w-0">
      <dl className="grid grid-cols-[minmax(0,1fr)] gap-2 @[420px]/facts:grid-cols-2">
        {children}
      </dl>
    </div>
  );
}

function Fact({
  label,
  children,
}: {
  label: string;
  children: ReactNode;
}): JSX.Element {
  return (
    <div className="flex min-w-0 flex-col gap-0.5">
      <dt className="text-label text-fg-subtle">
        {label}
      </dt>
      <dd className="flex min-w-0 items-center">{children}</dd>
    </div>
  );
}

function Group({
  label,
  children,
}: {
  label: string;
  children: ReactNode;
}): JSX.Element {
  return (
    <section aria-label={label} className="flex min-w-0 flex-col gap-1.5">
      <h3 className="text-label text-fg-subtle">
        {label}
      </h3>
      {children}
    </section>
  );
}

/** Floti has nothing to say here, and says that rather than painting a zero. */
function Unknown({ children }: { children: ReactNode }): JSX.Element {
  return <span className="text-meta text-fg-subtle italic">{children}</span>;
}

/**
 * Whether a port is reachable from anywhere but this machine.
 *
 * A wildcard bind is the consequential one and it is worth saying out loud: a
 * dev server on `127.0.0.1` cannot collide with anybody else's machine, and one
 * on `0.0.0.0` can.
 */
function isLoopbackOnly(port: SessionPort): boolean {
  if (port.addresses.length === 0) return false;
  return port.addresses.every(
    (address) =>
      address === "127.0.0.1" ||
      address === "::1" ||
      address.startsWith("127."),
  );
}

function Ports({
  resources,
  forwards,
}: {
  resources: SessionResources | null;
  forwards: SessionPortForwards | undefined;
}): JSX.Element {
  return (
    <Group label="Ports">
      {resources === null || resources.ports === null ? (
        // Not an empty list. "The socket query could not run" and "this session
        // is listening on nothing" are different claims, and only one of them
        // is something to act on.
        <p data-ports-unknown className="text-secondary text-fg-subtle">
          <Unknown>Unknown</Unknown>. Floti could not read the listening ports.
        </p>
      ) : resources.ports.length === 0 ? (
        <p className="text-secondary text-fg-subtle">
          No process in this session is listening on a port.
        </p>
      ) : (
        <ul className="flex flex-col gap-1">
          {resources.ports.map((port) => (
            <li
              key={`${String(port.pid)}:${String(port.port)}`}
              data-session-port={port.port}
              className="flex min-w-0 items-center gap-2 rounded-raised px-2.5 py-1"
            >
              <PlugIcon
                width={11}
                height={11}
                className="shrink-0 text-fg-subtle"
              />
              <span className="shrink-0 font-mono text-code tabular-nums text-fg">
                {port.port}
              </span>
              <span className="min-w-0 flex-1 truncate font-mono text-meta text-fg-muted">
                {port.process}
                <span className="ml-2 text-fg-subtle">
                  {forwards?.forwarded.has(port.port) === true
                    ? `localhost:${String(forwards.forwarded.get(port.port))}`
                    : String(port.pid)}
                </span>
              </span>
              <Chip
                tone={isLoopbackOnly(port) ? "neutral" : "warn"}
                dense
                icon={<GlobeIcon width={9} height={9} />}
                title={port.addresses.join(", ")}
              >
                {isLoopbackOnly(port)
                  ? "loopback"
                  : (port.addresses[0] ?? "unknown")}
              </Chip>
              {forwards !== undefined && (
                <Button
                  size="sm"
                  kind="quiet"
                  aria-label={`Open port ${String(port.port)} in browser`}
                  onClick={() => forwards.onOpen(port.port)}
                >
                  Open in browser
                </Button>
              )}
            </li>
          ))}
        </ul>
      )}
      {forwards?.problem != null && (
        <p role="alert" className="text-secondary text-danger">
          {forwards.problem}
        </p>
      )}
    </Group>
  );
}

function Tree({
  resources,
}: {
  resources: SessionResources | null;
}): JSX.Element {
  if (resources === null || resources.processes === null) {
    return (
      <Group label="Processes">
        <p
          data-tree-unknown
          className="text-secondary text-fg-subtle"
        >
          <Unknown>Unknown</Unknown>. Floti could not read the processes.
        </p>
      </Group>
    );
  }

  if (!resources.rootSeen) {
    return (
      <Group label="Processes">
        <p className="text-secondary text-fg-subtle">
          The session&rsquo;s process was not running at the last check.
        </p>
      </Group>
    );
  }

  const children = resources.processes.filter((process) => process.depth > 0);

  return (
    <Group label="Processes">
      {children.length === 0 ? (
        <p className="text-secondary text-fg-subtle">
          Only the session itself was running at the last check.
        </p>
      ) : (
        <ul data-session-tree className="flex flex-col">
          {resources.processes.map((process) => (
            <TreeRow key={process.pid} process={process} />
          ))}
        </ul>
      )}
      <p className="text-meta text-fg-subtle">
        Checked every {PASS_SECONDS}s.
      </p>
    </Group>
  );
}

function TreeRow({ process }: { process: SessionProcess }): JSX.Element {
  return (
    <li
      data-tree-pid={process.pid}
      className="flex min-w-0 items-baseline gap-2 rounded-small px-1.5 py-[3px] hover:bg-fill-faint"
      // Indented by depth rather than nested, because a list of twelve
      // processes six deep in nested `<ul>`s spends most of its width on
      // structure that a 12px step already says.
      style={{ paddingLeft: `${String(6 + process.depth * 12)}px` }}
      title={process.commandLine ?? undefined}
    >
      <span className="shrink-0 font-mono text-meta text-fg">
        {process.name}
      </span>
      <span className="shrink-0 font-mono text-meta tabular-nums text-fg-subtle">
        {process.pid}
      </span>
      {process.ports !== null && process.ports.length > 0 && (
        <span className="shrink-0 font-mono text-meta tabular-nums text-accent-text">
          :{process.ports.join(" :")}
        </span>
      )}
      <span
        className={cn(
          "min-w-0 flex-1 truncate font-mono text-meta",
          process.commandLine === null
            ? "text-fg-subtle italic"
            : "text-fg-muted",
        )}
      >
        {process.commandLine ?? "command line not readable"}
      </span>
    </li>
  );
}
