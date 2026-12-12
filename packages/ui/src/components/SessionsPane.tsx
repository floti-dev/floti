import { useState, type JSX, type ReactNode } from "react";
import type {
  HostFlotiVerdict,
  LaunchedAs,
  LiveSession,
  PermissionMode,
  SessionPort,
  SessionProcess,
  SessionRecord,
  SessionResources,
} from "@floti/core";
import { liveSessionId, sessionGivenName } from "@floti/core/types";
import { cn } from "../lib/cn";
import { shortcutLabel } from "../lib/platform";
import { ROW_SELECTED } from "../lib/rows";
import {
  SESSION_STATE_DOT,
  SESSION_STATE_LABEL,
  type SessionState,
} from "../lib/sessionstate";
import { formatAge, formatMoment } from "../lib/time";
import { AgentTag } from "./AgentTag";
import { Chip } from "./Chip";
import { EmptyState } from "./EmptyState";
import { PaneBack } from "./PaneBack";
import {
  agentCliName,
  BackendIcon,
  BranchIcon,
  GlobeIcon,
  PlugIcon,
  TerminalIcon,
  RefreshIcon,
  WarnIcon,
} from "./icons";
import { PAGE_BAR, PAGE_LIST_BESIDE } from "../lib/page";

/**
 * Every live Claude Code session on this machine, and what Floti's own are
 * holding.
 *
 * ## The scope split, which falls out rather than being imposed
 *
 * **Listing is machine-wide.** A `claude` started in Windows Terminal registers
 * beside anything Floti hosts, and it collides with a working tree exactly as
 * hard as a tab does. Leaving it out would make this pane answer the one
 * question it exists for - "is anybody else in this repository" - wrongly, and
 * quietly. Same rule `browser_tabs` established from the other side: listing is
 * not driving.
 *
 * **Detail is Floti's own.** Branch, argv, the process tree, the ports: Floti has
 * none of that for a session it did not spawn, so the degradation needs no
 * special case. A foreign row carries what the registry recorded and says so;
 * there is nothing to hide because there is nothing to know.
 *
 * ## Why a process tree belongs in Floti at all
 *
 * Because Floti spawned the pty, so the tree under it is **Floti's own process
 * tree** - not a reading of anybody's conversation. Nothing here parses session
 * output. What it buys is the answer metadata cannot give: that a session has a
 * container up and a dev server on 5173, which is what stops the next agent
 * being pointed at the same port.
 *
 * ## What it never merges
 *
 * "Could not look" and "nothing there" are different claims and this pane keeps
 * them apart at every level - the tree, the ports, and each process's command
 * line. A pass that failed says **unknown**; a pass that succeeded over a
 * childless session says so in those words. The alternative - an empty list for
 * both - would tell somebody a session is holding nothing at exactly the moment
 * Floti had failed to ask.
 *
 * A pass is also a **sample** and says so on screen. Long-lived children are
 * the point here; a `rg` that started and finished between two passes was never
 * caught, and the pane claims no more than it saw.
 */

/** How often main re-reads the tree while this pane is open. See `resources.ts`. */
const PASS_SECONDS = 4;

export interface SessionsPaneProps {
  /** Every live session on the machine, hosted first. */
  sessions: readonly LiveSession[];
  /** When main last read the registry, epoch ms. Null before the first answer. */
  readAtMs: number | null;
  /**
   * Floti's own rows, by session id - the detail half for a hosted session.
   *
   * Passed in rather than duplicated onto `LiveSession`: this is the same row
   * the tab strip is drawn from, and a second copy of a session's argv would be
   * a second thing to keep true.
   */
  records: ReadonlyMap<number, SessionRecord>;
  /**
   * This PC's profiles' names by id, for what a session was launched with.
   * Absent, a profile is named by nothing but whether there was one.
   */
  profileNames?: ReadonlyMap<number, string> | undefined;
  /** What each hosted session is holding, by session id. */
  resources: ReadonlyMap<number, SessionResources>;
  /** The row on screen, by its `liveSessionId`. Null for none. */
  selectedId: string | null;
  onSelect: (session: LiveSession | null) => void;
  /** Brings a hosted session's terminal tab forward, opening one here when it has none. */
  onOpenSession?: ((id: number) => void) | undefined;
  /**
   * With sessions in a host: the running sessions this device has no tab for.
   * Every device sees every session, and which have a tab is each device's
   * own, so these are listed as not open here, with Open and End.
   */
  notOpenHere?: readonly SessionRecord[] | undefined;
  /** Ends a session, after the confirmation naming its host. */
  onEndSession?: ((id: number) => void) | undefined;
  /**
   * Shows a session its agent runs in the background in a new tab, through
   * the agent's own attach. Rejects with a sentence when it could not.
   */
  onOpenBackground?: ((session: LiveSession) => Promise<void>) | undefined;
  /**
   * Ends a background session through the agent's own stop, which keeps its
   * conversation. Rejects with a sentence when it could not.
   */
  onStopBackground?: ((session: LiveSession) => Promise<void>) | undefined;
  onReveal: (path: string) => void;
  /** The empty state's New session: this PC's launcher. */
  onNewSession?: (() => void) | undefined;
  /**
   * Why this PC's sessions could not be read, while no answer has come since.
   * With nothing listed it says Unknown and this, never that nothing runs.
   */
  listError?: string | null | undefined;
  /** That Unknown's Try again: reads this PC's sessions again. */
  onRetry?: (() => void) | undefined;
  /** Docked beside a session split: list *or* detail, never both. */
  compact?: boolean | undefined;
  /**
   * The hosts on other computers this device has added, in the order they
   * were added, each with its running sessions. With any, the list is grouped
   * by host: this PC first, everything above under it, then each of these
   * under its name.
   */
  remoteHosts?: readonly SessionsPaneHost[] | undefined;
}

/** A host on another computer, and its running sessions as this device last heard them. */
export interface SessionsPaneHost {
  id: string;
  name: string;
  /**
   * Whether this device's link to it is up. While it is not, its rows are
   * dimmed and say it is not connected and retrying: nothing there ended.
   */
  connected: boolean;
  sessions: readonly SessionsPaneRemoteSession[];
  /**
   * Its floti refused this device's hello (P6): too old, which Update floti
   * fixes there, or newer, which updating the desktop on this PC fixes. `host` is the
   * protocol its floti speaks and `client` this desktop's. `older` is a
   * connected host whose floti is older than this desktop's, which Update floti
   * fixes too: `host` is its floti version and `client` this desktop's.
   */
  floti?: HostFlotiVerdict | null | undefined;
  /** Starts the yes-first update of its floti, in Settings > Hosts. */
  onUpdateFloti?: (() => void) | undefined;
  /** Opens a tab here for one of its sessions this device has none for, through that host. */
  onOpenSession?: ((key: string) => void) | undefined;
  /** Ends one of its sessions, through that host, after the confirmation naming it. */
  onEndSession?: ((key: string) => void) | undefined;
  /**
   * Forwards `port` of one of its sessions to this PC's loopback and opens it
   * in the Browser tab.
   */
  onOpenPort?: ((key: string, port: number) => void) | undefined;
}

/** One running session on a host on another computer. */
export interface SessionsPaneRemoteSession {
  /** Unique across every host, so it never meets this PC's session ids. */
  key: string;
  name: string;
  /** What its agent says it is doing (`session_title`); absent until it says. */
  title?: string | undefined;
  /** The agent it was started as, drawn as its agent tag after the name; absent for none. */
  agent?: string | undefined;
  /** The backend running it, by the host's id; absent where the host did not say. */
  backend?: string | undefined;
  cwd: string;
  state: SessionState;
  /**
   * Whether this device has a tab for it. One without is listed as not open
   * here, with Open and End, as this PC's are.
   */
  openHere?: boolean | undefined;
  /**
   * The ports its process tree listens on there, from that host's own pass
   * while this pane looks. Null or absent while that is not known.
   */
  ports?: readonly SessionPort[] | null | undefined;
  /** Each of those ports forwarded to this PC now: its port there, and the one on this PC's loopback. */
  forwarded?: ReadonlyMap<number, number> | undefined;
  /** Why the last Open in browser for one of its ports did not open, in a sentence. */
  portProblem?: string | null | undefined;
}

/** What the window calls this PC's own host where hosts are listed together. */
const THIS_PC = "This PC";

/**
 * What a live session's dot says.
 *
 * `running` for a session that is alive and publishing nothing, which is the
 * same fallback the tab uses and for the same reason: a status this build does
 * not recognise, or a record that has not appeared yet, must degrade to "alive"
 * rather than to a guess.
 */
function stateOf(session: LiveSession): SessionState {
  return session.activity ?? "running";
}

function nameOf(session: LiveSession): string {
  if (session.name !== null) return session.name;
  // Its pid is its agent's shared server, the same on every one of them.
  return session.sharedProcess
    ? `${agentCliName(session.backend)} session`
    : `pid ${String(session.pid)}`;
}

/** A row's tooltip first line: its name, and what its agent says it is doing when it has said. */
function nameLine(name: string, title: string | undefined): string {
  return title === undefined ? name : `${name}: ${title}`;
}

/** The agent a session's record says it was started as, or undefined for none. */
function agentOf(
  record: Pick<SessionRecord, "agent"> | null | undefined,
): string | undefined {
  const agent = record?.agent;
  return typeof agent === "string" && agent !== "" ? agent : undefined;
}

/**
 * A row's name, after the brand mark of the agent CLI running it, and beside
 * it, muted, what the session's agent says it is doing (`session_title`).
 * The name is what the user calls it and stays whole while it can; the title
 * gives way first, and is not drawn at all until the agent has set one.
 */
function SessionName({
  name,
  title,
  agent,
  backend,
}: {
  name: string;
  title: string | undefined;
  /** The agent it was started as: its agent tag follows the name. */
  agent?: string | undefined;
  /** The backend running it, by the host's id: its mark leads the name. None where the host did not say. */
  backend?: string | undefined;
}): JSX.Element {
  return (
    <span className="flex min-w-0 flex-1 items-baseline gap-2">
      {backend !== undefined && (
        <BackendIcon
          backend={backend}
          labelled
          width={12}
          height={12}
          data-session-backend={backend}
          className="shrink-0 self-center text-fg-muted"
        />
      )}
      <span
        className={cn(
          "min-w-0 truncate text-[12.5px] text-fg",
          title === undefined && agent === undefined
            ? "flex-1"
            : "max-w-[60%] shrink-0",
        )}
      >
        {name}
      </span>
      {agent !== undefined && (
        <AgentTag name={agent} className="max-w-[96px] self-center" />
      )}
      {title !== undefined && (
        <span
          data-session-title
          className="min-w-0 flex-1 truncate text-[11.5px] text-fg-muted"
        >
          {title}
        </span>
      )}
    </span>
  );
}

export function SessionsPane({
  sessions,
  readAtMs,
  records,
  profileNames,
  resources,
  selectedId,
  onSelect,
  onOpenSession,
  notOpenHere = [],
  onEndSession,
  onOpenBackground,
  onStopBackground,
  onReveal,
  onNewSession,
  listError = null,
  onRetry,
  compact = false,
  remoteHosts = [],
}: SessionsPaneProps): JSX.Element {
  const selected =
    sessions.find((session) => liveSessionId(session) === selectedId) ?? null;
  const showList = !compact || selected === null;
  const showDetail = !compact || selected !== null;

  // A session not open here is listed once, under its own heading.
  const elsewhere = new Set(notOpenHere.map((record) => record.id));
  const hosted = sessions.filter((session) => session.hostSessionId !== null);
  const hostedHere = hosted.filter(
    (session) => !elsewhere.has(session.hostSessionId!),
  );
  const foreign = sessions.filter((session) => session.hostSessionId === null);
  // A session its agent runs in the background is listed as what it is, not
  // as one somebody started outside Floti.
  const background = foreign.filter((session) => session.background !== null);
  const outside = foreign.filter((session) => session.background === null);

  /*
   * Directories with more than one live session in them.
   *
   * The same collision the launch warning is about, seen from the list rather
   * than from the launch button. Counted over every session whoever started it,
   * because two sessions in one working tree is the same problem whether or not
   * Floti started both.
   */
  const crowded = new Set<string>();
  const seenDirs = new Set<string>();
  for (const session of sessions) {
    if (session.cwd === null) continue;
    const key = session.cwd.toLowerCase();
    if (seenDirs.has(key)) crowded.add(key);
    seenDirs.add(key);
  }

  // Nothing anywhere: the list says so once, and the detail beside it is blank.
  const nothing =
    sessions.length === 0 &&
    notOpenHere.length === 0 &&
    remoteHosts.length === 0;

  /*
   * This PC with nothing listed: could it look? Until the first answer
   * nothing has been read, and a read that failed says Unknown and why -
   * "No sessions yet" is only ever the registry's own answer.
   */
  const thisPcUnread =
    sessions.length === 0 && notOpenHere.length === 0
      ? listError !== null
        ? "unknown"
        : readAtMs === null
          ? "reading"
          : null
      : null;
  const unknown = (
    <EmptyState
      size="list"
      name="sessions-unknown"
      icon={<TerminalIcon width={18} height={18} />}
      title="Unknown"
      action={
        onRetry === undefined
          ? undefined
          : {
              label: "Try again",
              icon: <RefreshIcon width={12} height={12} />,
              secondary: true,
              onClick: onRetry,
            }
      }
    >
      {`Floti could not list the sessions on this machine. ${listError ?? ""}`}
    </EmptyState>
  );
  const reading = (
    <p
      data-sessions-reading
      className="px-2.5 py-2 text-[11px] text-fg-subtle"
    >
      Reading the sessions…
    </p>
  );

  // This PC's list: every session on this machine, as it has always been drawn.
  const thisPc = (
    <>
      {thisPcUnread === "unknown" ? (
        unknown
      ) : thisPcUnread === "reading" ? (
        reading
      ) : sessions.length === 0 && notOpenHere.length === 0 ? (
        <EmptyState
          size="list"
          name="sessions-list"
          icon={<TerminalIcon width={18} height={18} />}
          title="No sessions yet"
          action={
            onNewSession === undefined
              ? undefined
              : {
                  label: "New session",
                  keys: shortcutLabel("N"),
                  onClick: onNewSession,
                }
          }
        >
          Start an agent in one of your workspaces.
        </EmptyState>
      ) : (
        <>
          {notOpenHere.length > 0 && (
            <Section label="Not open here" count={notOpenHere.length}>
              {notOpenHere.map((record) => (
                <NotOpenRow
                  key={record.id}
                  record={record}
                  live={
                    hosted.find(
                      (session) => session.hostSessionId === record.id,
                    ) ?? null
                  }
                  onOpen={onOpenSession}
                  onEnd={onEndSession}
                />
              ))}
            </Section>
          )}

          <Section label="In Floti" count={hostedHere.length}>
            {hostedHere.map((session) => (
              <Row
                key={liveSessionId(session)}
                session={session}
                title={
                  session.hostSessionId === null
                    ? undefined
                    : records.get(session.hostSessionId)?.title
                }
                agent={
                  session.hostSessionId === null
                    ? undefined
                    : agentOf(records.get(session.hostSessionId))
                }
                backend={
                  session.hostSessionId === null
                    ? undefined
                    : records.get(session.hostSessionId)?.backend
                }
                selected={liveSessionId(session) === selectedId}
                crowded={
                  session.cwd !== null && crowded.has(session.cwd.toLowerCase())
                }
                resources={
                  session.hostSessionId === null
                    ? undefined
                    : resources.get(session.hostSessionId)
                }
                onSelect={onSelect}
              />
            ))}
            {hostedHere.length === 0 && (
              <p className="px-2.5 py-2 text-[11px] text-fg-subtle">
                {notOpenHere.length === 0
                  ? "Floti is hosting no sessions."
                  : "No session is open here."}
              </p>
            )}
          </Section>

          {/* Its own group rather than a badge on a flat list. The
              difference is not decoration: everything below this
              heading has a different set of knowable facts, and a
              heading is how a list says that once instead of on every
              row. */}
          {background.length > 0 && (
            <Section label="In the background" count={background.length}>
              {background.map((session) => (
                <Row
                  key={liveSessionId(session)}
                  session={session}
                  selected={liveSessionId(session) === selectedId}
                  crowded={
                    session.cwd !== null &&
                    crowded.has(session.cwd.toLowerCase())
                  }
                  onSelect={onSelect}
                />
              ))}
            </Section>
          )}

          {outside.length > 0 && (
            <Section label="Elsewhere on this machine" count={outside.length}>
              {outside.map((session) => (
                <Row
                  key={liveSessionId(session)}
                  session={session}
                  selected={liveSessionId(session) === selectedId}
                  crowded={
                    session.cwd !== null &&
                    crowded.has(session.cwd.toLowerCase())
                  }
                  onSelect={onSelect}
                />
              ))}
            </Section>
          )}
        </>
      )}
    </>
  );

  return (
    // On the pane (DESIGN.md 3): the bar, then the list beside the detail.
    <div data-sessions-pane className="flex h-full min-h-0 flex-col">
      {/* The strip measures **itself**, not the window - DESIGN.md's pane-header
          rule, which is about the box a pane actually occupies. Docked beside a
          session split at the window's `minWidth` this is 171px, and the age
          on the right is `shrink-0`, so without a threshold it painted past the
          island's own edge and read as "read just". */}
      <header
        data-pane-header="sessions"
        className={cn(PAGE_BAR, "@container/head")}
      >
        <p className="hidden min-w-0 truncate text-[11px] text-fg-subtle @[300px]/head:block">
          {thisPcUnread === "unknown"
            ? "Unknown: the sessions could not be listed"
            : thisPcUnread === "reading"
              ? "Reading the sessions…"
              : sessions.length === 0
            ? "No agent session is running on this machine"
            : [
                describeCount(hosted.length, "in Floti"),
                ...(background.length === 0
                  ? []
                  : [describeCount(background.length, "in the background")]),
                describeCount(outside.length, "outside Floti"),
              ].join(" · ")}
        </p>
        <span className="flex-1" />
        {readAtMs !== null && (
          <span
            className="hidden shrink-0 text-[10.5px] tabular-nums text-fg-subtle @[260px]/head:inline"
            title={`The agents' session records were last read ${formatMoment(readAtMs)}`}
          >
            {formatAge(readAtMs) === "now"
              ? "read just now"
              : `read ${formatAge(readAtMs)} ago`}
          </span>
        )}
      </header>

      <div className="flex min-h-0 flex-1">
        {/* ------------------------------------------------------------- */}
        {/* The list - machine-wide                                        */}
        {/* ------------------------------------------------------------- */}
        {showList && (
          <div
            className={cn(
              "flex flex-col overflow-hidden",
              compact
                ? "min-w-0 flex-1"
                : cn(
                    "w-[38%] max-w-[520px] min-w-[320px] shrink-0",
                    PAGE_LIST_BESIDE,
                  ),
            )}
          >
            <div className="min-h-0 flex-1 overflow-y-auto p-2">
              {remoteHosts.length === 0 ? (
                thisPc
              ) : (
                <>
                  <HostSection id="local" name={THIS_PC} connected>
                    {thisPcUnread === "unknown" ? (
                      unknown
                    ) : thisPcUnread === "reading" ? (
                      reading
                    ) : sessions.length === 0 && notOpenHere.length === 0 ? (
                      <p className="px-2.5 py-2 text-[11px] text-fg-subtle">
                        Nothing is running on this PC.
                      </p>
                    ) : (
                      thisPc
                    )}
                  </HostSection>
                  {remoteHosts.map((host) => (
                    <HostSection
                      key={host.id}
                      id={host.id}
                      name={host.name}
                      connected={host.connected}
                      floti={host.floti ?? null}
                      onUpdateFloti={host.onUpdateFloti}
                      remote
                    >
                      {host.sessions.map((session) => (
                        <RemoteRow
                          key={session.key}
                          session={session}
                          onOpen={host.onOpenSession}
                          onEnd={host.onEndSession}
                          onOpenPort={host.onOpenPort}
                        />
                      ))}
                      {host.sessions.length === 0 && (
                        <p className="px-2.5 py-2 text-[11px] text-fg-subtle">
                          {host.connected
                            ? "Nothing is running there."
                            : "Nothing listed yet."}
                        </p>
                      )}
                    </HostSection>
                  ))}
                </>
              )}
            </div>
          </div>
        )}

        {/* ------------------------------------------------------------- */}
        {/* The detail - Floti's own, for the sessions Floti has one for      */}
        {/* ------------------------------------------------------------- */}
        {showDetail && (
          <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
            {compact && selected !== null && (
              <PaneBack label="All sessions" onBack={() => onSelect(null)} />
            )}
            <div className="min-h-0 flex-1 overflow-y-auto">
              {selected === null ? (
                nothing || thisPcUnread !== null ? null : (
                  <NothingSelected count={sessions.length} />
                )
              ) : (
                <Detail
                  // Remounted per session, so nothing from one row's tree is
                  // still on screen under the next one's heading.
                  key={liveSessionId(selected)}
                  session={selected}
                  profileNames={profileNames}
                  record={
                    selected.hostSessionId === null
                      ? null
                      : (records.get(selected.hostSessionId) ?? null)
                  }
                  resources={
                    selected.hostSessionId === null
                      ? null
                      : (resources.get(selected.hostSessionId) ?? null)
                  }
                  {...(onOpenSession ? { onOpenSession } : {})}
                  onOpenBackground={onOpenBackground}
                  onStopBackground={onStopBackground}
                  onReveal={onReveal}
                />
              )}
            </div>
          </div>
        )}
      </div>
    </div>
  );
}

/**
 * One host's part of the list: its name, then its sessions. A host this device
 * is not connected to is dimmed and says it is retrying; its sessions are still
 * running there, so its rows stay, dimmed with it.
 */
function HostSection({
  id,
  name,
  connected,
  floti = null,
  onUpdateFloti,
  remote = false,
  children,
}: {
  id: string;
  name: string;
  connected: boolean;
  floti?: SessionsPaneHost["floti"];
  onUpdateFloti?: (() => void) | undefined;
  remote?: boolean;
  children: ReactNode;
}): JSX.Element {
  return (
    <section
      aria-label={name}
      data-sessions-host={id}
      data-sessions-host-connected={connected}
      className="mb-2"
    >
      <div className="flex min-w-0 items-center gap-2 px-2.5 pt-1.5 pb-1">
        <span
          aria-hidden
          className={cn(
            "size-1.5 shrink-0 rounded-full",
            connected ? "bg-success" : "bg-warn",
          )}
        />
        <span
          className={cn(
            "min-w-0 truncate text-[12px] font-medium text-fg",
            remote && "font-mono",
          )}
        >
          {name}
        </span>
        {(!connected || floti?.verdict === "older") && (
          <span
            data-sessions-host-floti={floti?.verdict}
            className="shrink-0 text-[11px] text-warn"
          >
            {floti === null
              ? "not connected, retrying"
              : floti.verdict === "tooOld"
                ? "floti too old"
                : floti.verdict === "older"
                  ? "older floti"
                  : "newer floti"}
          </span>
        )}
      </div>
      {floti !== null && (!connected || floti.verdict === "older") && (
        <div className="flex min-w-0 items-center gap-2 px-2.5 pb-1.5 pl-[22px]">
          <span className="min-w-0 flex-1 text-[11px] leading-[1.4] text-fg-muted">
            {floti.verdict === "tooOld"
              ? `Its floti speaks protocol ${floti.host}; this Floti speaks ${floti.client}.`
              : floti.verdict === "older"
                ? `It runs floti ${floti.host}; this Floti carries ${floti.client}.`
                : `It speaks protocol ${floti.host}; this Floti speaks ${floti.client}. Update Floti on this PC.`}
          </span>
          {floti.verdict !== "newer" && onUpdateFloti !== undefined && (
            <button
              type="button"
              data-sessions-host-update={id}
              onClick={onUpdateFloti}
              className="shrink-0 rounded-well border border-accent px-2 py-0.5 text-[11px] text-accent-text transition-colors hover:bg-accent-soft"
            >
              Update floti
            </button>
          )}
        </div>
      )}
      <div className={cn(!connected && "opacity-50")}>{children}</div>
    </section>
  );
}

/**
 * A running session on another computer's host: its state, name and folder.
 * One this device has no tab for is not open here, and offers Open and End,
 * each through that host. Under it, each port it listens on there, with Open
 * in browser.
 */
function RemoteRow({
  session,
  onOpen,
  onEnd,
  onOpenPort,
}: {
  session: SessionsPaneRemoteSession;
  onOpen?: ((key: string) => void) | undefined;
  onEnd?: ((key: string) => void) | undefined;
  onOpenPort?: ((key: string, port: number) => void) | undefined;
}): JSX.Element {
  const notOpen = session.openHere === false;
  const ports = session.ports ?? [];
  const problem = session.portProblem ?? null;
  return (
    <>
      <div
        data-remote-session={session.key}
        data-not-open-here={notOpen ? session.key : undefined}
        title={`${nameLine(session.name, session.title)} - ${SESSION_STATE_LABEL[session.state]}${notOpen ? ", not open here" : ""}\n${session.cwd}`}
        className="flex min-w-0 items-center gap-2 rounded-raised px-2.5 py-row transition-colors hover:bg-hover"
      >
        <span className="flex min-w-0 flex-1 flex-col gap-0.5">
          <span className="flex min-w-0 items-center gap-2">
            <span
              aria-hidden
              data-session-dot
              className={cn(
                "size-1.5 shrink-0 rounded-full",
                SESSION_STATE_DOT[session.state],
              )}
            />
            <SessionName
              name={session.name}
              title={session.title}
              agent={session.agent}
              backend={session.backend}
            />
            {notOpen && (
              <span className="shrink-0 text-[10.5px] text-fg-subtle">
                not open here
              </span>
            )}
          </span>
          <span className="min-w-0 truncate pl-[14px] font-mono text-[10.5px] text-fg-subtle">
            {session.cwd}
          </span>
        </span>
        {notOpen && onOpen !== undefined && (
          <button
            type="button"
            data-not-open-here-open
            aria-label={`Open ${session.name}`}
            onClick={() => onOpen(session.key)}
            className="shrink-0 rounded-well border border-border-strong px-2.5 py-0.5 text-[11.5px] text-fg transition-colors hover:bg-hover"
          >
            Open
          </button>
        )}
        {notOpen && onEnd !== undefined && (
          // Danger in the text and the hover wash, never a fill (DESIGN.md).
          <button
            type="button"
            data-not-open-here-end
            aria-label={`End ${session.name}`}
            onClick={() => onEnd(session.key)}
            className="shrink-0 rounded-well border border-danger/50 px-2.5 py-0.5 text-[11.5px] text-danger transition-colors hover:bg-danger/10"
          >
            End
          </button>
        )}
      </div>
      {ports.length > 0 && (
        <ul className="flex flex-col gap-0.5 pt-0.5 pr-2.5 pb-1 pl-[24px]">
          {ports.map((port) => {
            const local = session.forwarded?.get(port.port) ?? null;
            return (
              <li
                key={`${String(port.pid)}:${String(port.port)}`}
                data-remote-port={`${session.key}:${String(port.port)}`}
                title={describePort(port)}
                className="flex min-w-0 items-center gap-2 rounded-well bg-surface-raised px-2.5 py-1"
              >
                <PlugIcon
                  width={11}
                  height={11}
                  className="shrink-0 text-accent"
                />
                <span className="shrink-0 font-mono text-[11.5px] tabular-nums text-fg">
                  {port.port}
                </span>
                <span className="min-w-0 flex-1 truncate font-mono text-[10.5px] text-fg-muted">
                  {port.process}
                  {local !== null && (
                    <span className="text-fg-subtle">
                      {" · "}
                      <span data-port-forwarded>
                        forwarded to localhost:{local}
                      </span>
                    </span>
                  )}
                </span>
                {onOpenPort !== undefined && (
                  <button
                    type="button"
                    onClick={() => onOpenPort(session.key, port.port)}
                    className="shrink-0 rounded-well border border-border-strong px-2 py-0.5 text-[11px] text-fg transition-colors hover:bg-hover"
                  >
                    Open in browser
                  </button>
                )}
              </li>
            );
          })}
        </ul>
      )}
      {problem !== null && (
        <p
          data-remote-port-problem={session.key}
          className="pr-2.5 pb-1 pl-[24px] text-[11px] leading-[1.4] text-warn"
        >
          {problem}
        </p>
      )}
    </>
  );
}

function describeCount(n: number, suffix: string): string {
  return `${String(n)} ${n === 1 ? "session" : "sessions"} ${suffix}`;
}

// ---------------------------------------------------------------------------
// The list
// ---------------------------------------------------------------------------

function Section({
  label,
  count,
  children,
}: {
  label: string;
  count: number;
  children: ReactNode;
}): JSX.Element {
  return (
    <section aria-label={label} className="mb-1">
      <div className="flex items-center gap-1.5 px-2.5 py-1.5">
        <span className="text-[10px] font-semibold tracking-[.07em] text-fg-subtle uppercase">
          {label}
        </span>
        <span className="text-[9.5px] tabular-nums text-fg-subtle">
          {count}
        </span>
      </div>
      {children}
    </section>
  );
}

/**
 * One session, in the shape every list row in this app has: a state dot where a
 * kind icon would go, the name above, machine data below, a count pinned right
 * (DESIGN.md 5).
 *
 * The row carries no buttons. What there is to do with a session - bring its
 * terminal forward, look at what it is holding - is on the pane it opens, which
 * has room to say it.
 */
function Row({
  session,
  title,
  agent,
  backend,
  selected,
  crowded,
  resources,
  onSelect,
}: {
  session: LiveSession;
  /** What its agent says it is doing, from the host's record; only a hosted session has one. */
  title?: string | undefined;
  /** The agent it was started as, from the host's record. */
  agent?: string | undefined;
  /** The backend running it, from the host's record. */
  backend?: string | undefined;
  selected: boolean;
  crowded: boolean;
  resources?: SessionResources | undefined;
  onSelect: (session: LiveSession) => void;
}): JSX.Element {
  const state = stateOf(session);
  const name = nameOf(session);
  const ports = resources?.ports ?? null;

  return (
    <button
      type="button"
      aria-current={selected}
      data-session-pid={session.pid}
      data-session-id={liveSessionId(session)}
      data-session-state={state}
      data-session-hosted={session.hostSessionId !== null}
      onClick={() => onSelect(session)}
      title={`${nameLine(name, title)} - ${SESSION_STATE_LABEL[state]}\n${session.cwd ?? (session.detailsPending ? "working directory recorded from its first message" : "working directory not recorded")}`}
      className={cn(
        "relative flex w-full flex-col gap-0.5 rounded-raised px-2.5 py-row text-left transition-colors",
        selected ? ROW_SELECTED : "hover:bg-hover",
      )}
    >
      <span className="flex min-w-0 items-center gap-2">
        <span
          aria-hidden
          data-session-dot
          className={cn(
            "size-1.5 shrink-0 rounded-full",
            SESSION_STATE_DOT[state],
          )}
        />
        <SessionName name={name} title={title} agent={agent} backend={backend} />
        {session.waitingFor !== null && (
          // The CLI's own sentence, verbatim and never matched against - it
          // comes from whichever dialog is on top. It fits here where it does
          // not fit on a 240px tab, which is why the tab puts it in a hint.
          <Chip
            tone="warn"
            dense
            truncate
            title={`Waiting: ${session.waitingFor}`}
          >
            {session.waitingFor}
          </Chip>
        )}
        {session.activity === "error" && session.message !== null && (
          // The program's own message, from its OSC 7501 report, verbatim.
          <Chip
            tone="danger"
            dense
            truncate
            title={`Error: ${session.message}`}
          >
            {session.message}
          </Chip>
        )}
        {ports !== null && ports.length > 0 && (
          <Chip
            tone="accent"
            dense
            icon={<PlugIcon width={9} height={9} />}
            title={ports.map(describePort).join("\n")}
          >
            {ports.length}
          </Chip>
        )}
      </span>
      {/* Wrapping, with a floor under the path.
          The chips are `shrink-0` and the path is not, so in a 171px pane -
          this row docked beside a session split at the window's `minWidth` -
          "shared" and "starting" took the whole line and the path rendered as
          `C:…`, which identifies nothing. The path is the fact the row is
          *about*, so it keeps 8rem and the chips drop to a line of their own,
          which is the pane header's rule one level down: things wrap rather
          than starve the thing they sit beside. */}
      <span className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-0.5 pl-[14px]">
        <span className="min-w-[8rem] flex-1 truncate font-mono text-[10.5px] text-fg-subtle">
          {session.cwd ?? "(no working directory recorded)"}
        </span>
        {crowded && (
          // The collision, said in the list. Two sessions in one working tree
          // is the fact this whole surface exists to surface, so it is on the
          // row rather than only on the pane the row opens.
          <Chip
            tone="warn"
            dense
            icon={<WarnIcon width={9} height={9} />}
            title="More than one live session is running in this folder"
          >
            shared
          </Chip>
        )}
        {!session.registered && (
          <Chip
            tone="neutral"
            dense
            title={`Floti holds this process; ${backend === undefined ? "the agent" : agentCliName(backend)} has not written its record yet`}
          >
            starting
          </Chip>
        )}
        {session.background !== null && (
          <Chip
            tone="neutral"
            dense
            title={backgroundHint(session.background.attached)}
          >
            {BACKGROUND_LABEL}
          </Chip>
        )}
      </span>
    </button>
  );
}

/**
 * A session running in the host that this device has no tab for. The one row
 * in this pane that carries buttons: there is no tab to bring forward, and
 * opening one or ending the session are the two things there are to do.
 */
function NotOpenRow({
  record,
  live,
  onOpen,
  onEnd,
}: {
  record: SessionRecord;
  /** Its registry row, when its agent has written one: the state dot. */
  live: LiveSession | null;
  onOpen?: ((id: number) => void) | undefined;
  onEnd?: ((id: number) => void) | undefined;
}): JSX.Element {
  const state = live === null ? "running" : stateOf(live);
  const name = sessionGivenName(record);
  return (
    <div
      data-not-open-here={record.id}
      title={`${nameLine(name, record.title)} - ${SESSION_STATE_LABEL[state]}, not open here\n${record.cwd}`}
      className="flex min-w-0 items-center gap-2 rounded-raised px-2.5 py-row transition-colors hover:bg-hover"
    >
      <span className="flex min-w-0 flex-1 flex-col gap-0.5">
        <span className="flex min-w-0 items-center gap-2">
          <span
            aria-hidden
            data-session-dot
            className={cn(
              "size-1.5 shrink-0 rounded-full",
              SESSION_STATE_DOT[state],
            )}
          />
          <SessionName
            name={name}
            title={record.title}
            agent={agentOf(record)}
            backend={record.backend}
          />
        </span>
        <span className="min-w-0 truncate pl-[14px] font-mono text-[10.5px] text-fg-subtle">
          {record.cwd}
        </span>
      </span>
      {onOpen !== undefined && (
        <button
          type="button"
          data-not-open-here-open
          aria-label={`Open ${name}`}
          onClick={() => onOpen(record.id)}
          className="shrink-0 rounded-well border border-border-strong px-2.5 py-0.5 text-[11.5px] text-fg transition-colors hover:bg-hover"
        >
          Open
        </button>
      )}
      {onEnd !== undefined && (
        // Danger in the text and the hover wash, never a fill (DESIGN.md).
        <button
          type="button"
          data-not-open-here-end
          aria-label={`End ${name}`}
          onClick={() => onEnd(record.id)}
          className="shrink-0 rounded-well border border-danger/50 px-2.5 py-0.5 text-[11.5px] text-danger transition-colors hover:bg-danger/10"
        >
          End
        </button>
      )}
    </div>
  );
}

/** What a background session is called wherever it is listed. */
const BACKGROUND_LABEL = "Background";

/** A background session's tooltip: what it is, and whether a terminal shows it now. */
function backgroundHint(attached: boolean): string {
  return attached
    ? "Runs in the background; a terminal is showing it now"
    : "Runs in the background, with no terminal showing it";
}

/**
 * A background session's two actions: Open shows it in a tab here through its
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
          <button
            type="button"
            data-background-open
            aria-label={`Open ${name}`}
            disabled={busy !== null}
            onClick={() => run("open", onOpen)}
            className={cn(
              "flex shrink-0 items-center gap-2 rounded-well border border-border-strong px-3 py-1",
              "text-[12px] text-fg transition-colors hover:bg-hover disabled:opacity-50",
            )}
          >
            <TerminalIcon width={13} height={13} className="text-accent" />
            {busy === "open" ? "Opening…" : "Open"}
          </button>
        )}
        {onStop !== undefined && (
          // Danger in the text and the hover wash, never a fill (DESIGN.md).
          <button
            type="button"
            data-background-stop
            aria-label={`Stop ${name}`}
            disabled={busy !== null}
            onClick={() => run("stop", onStop)}
            className="shrink-0 rounded-well border border-danger/50 px-3 py-1 text-[12px] text-danger transition-colors hover:bg-danger/10 disabled:opacity-50"
          >
            {busy === "stop" ? "Stopping…" : "Stop"}
          </button>
        )}
      </span>
      {problem !== null && (
        <span
          role="alert"
          data-background-problem
          className="max-w-[320px] text-right text-[11px] text-danger"
        >
          {problem}
        </span>
      )}
    </span>
  );
}

function NothingSelected({ count }: { count: number }): JSX.Element {
  return (
    <EmptyState
      name="sessions-detail"
      icon={<TerminalIcon width={18} height={18} />}
      title={count === 0 ? "No session running" : "Pick a session"}
    >
      {count === 0
        ? "Nothing is running on this machine."
        : "See what it is working in, and for Floti's own, the processes and ports it holds."}
    </EmptyState>
  );
}

// ---------------------------------------------------------------------------
// The detail
// ---------------------------------------------------------------------------

function Detail({
  session,
  record,
  profileNames,
  resources,
  onOpenSession,
  onOpenBackground,
  onStopBackground,
  onReveal,
}: {
  session: LiveSession;
  record: SessionRecord | null;
  profileNames: ReadonlyMap<number, string> | undefined;
  resources: SessionResources | null;
  onOpenSession?: ((id: number) => void) | undefined;
  onOpenBackground?: ((session: LiveSession) => Promise<void>) | undefined;
  onStopBackground?: ((session: LiveSession) => Promise<void>) | undefined;
  onReveal: (path: string) => void;
}): JSX.Element {
  const state = stateOf(session);
  const name = record === null ? nameOf(session) : sessionGivenName(record);
  const agent = agentOf(record);
  const hostSessionId = session.hostSessionId;
  const cwd = session.cwd;

  return (
    <div className="flex flex-col gap-4 p-4">
      <header className="flex flex-wrap items-center gap-2.5">
        <span
          aria-hidden
          className={cn(
            "size-2 shrink-0 rounded-full",
            SESSION_STATE_DOT[state],
          )}
        />
        <h2 className="min-w-0 truncate text-[15px] font-medium tracking-tight text-fg">
          {name}
        </h2>
        {agent !== undefined && <AgentTag name={agent} />}
        {/* A hairline outline in a semantic tone, never a fill - DESIGN.md 4's
            state chip. One word carrying the whole status of the thing on screen is exactly
            what that pill is for. */}
        <StateChip
          state={state}
          waitingFor={session.waitingFor}
          message={session.activity === "error" ? session.message : null}
        />
        {hostSessionId === null && (
          <span
            data-session-origin
            title={
              session.background === null
                ? undefined
                : backgroundHint(session.background.attached)
            }
            className="shrink-0 rounded-full border border-border-strong px-2.5 py-0.5 text-[10px] text-fg-muted"
          >
            {session.background === null ? "outside Floti" : BACKGROUND_LABEL}
          </span>
        )}
        <span className="flex-1" />
        {hostSessionId === null && session.background !== null && (
          <BackgroundActions
            session={session}
            onOpen={onOpenBackground}
            onStop={onStopBackground}
          />
        )}
        {hostSessionId !== null && onOpenSession && (
          <button
            type="button"
            data-open-session-tab
            onClick={() => onOpenSession(hostSessionId)}
            className={cn(
              "flex shrink-0 items-center gap-2 rounded-well border border-border-strong px-3 py-1",
              "text-[12px] text-fg transition-colors hover:bg-hover",
            )}
          >
            <TerminalIcon width={13} height={13} className="text-accent" />
            Show the terminal
          </button>
        )}
      </header>

      <Facts>
        {record?.title !== undefined && (
          // What its agent says it is doing, in its own words.
          <Fact label="Title">
            <span data-session-title className="text-[11.5px] text-fg-muted">
              {record.title}
            </span>
          </Fact>
        )}
        {agent !== undefined && (
          // What it was started as, and the file its instructions came from,
          // as the record names it: none for the host's built-in default and
          // for a row that does not say.
          <Fact label="Agent">
            <span data-session-agent className="flex min-w-0 items-center gap-2">
              <AgentTag name={agent} />
              {agentFileName(record) !== null && (
                <span className="min-w-0 truncate font-mono text-[11px] text-fg-subtle">
                  {agentFileName(record)}
                </span>
              )}
            </span>
          </Fact>
        )}
        <Fact label="Working directory">
          {cwd === null ? (
            <Unknown>
              {session.detailsPending
                ? "not recorded until its first message"
                : "not recorded"}
            </Unknown>
          ) : (
            <button
              type="button"
              onClick={() => onReveal(cwd)}
              title="Show in Explorer"
              className="min-w-0 truncate text-left font-mono text-[11px] text-fg-muted transition-colors hover:text-accent-text"
            >
              {cwd}
            </button>
          )}
        </Fact>
        {record?.branch != null && (
          <Fact label="Branch">
            <span className="flex items-center gap-1.5 font-mono text-[11px] text-fg-muted">
              <BranchIcon width={11} height={11} className="text-fg-subtle" />
              {record.branch}
            </span>
          </Fact>
        )}
        <Fact label="Process">
          <span className="font-mono text-[11px] tabular-nums text-fg-muted">
            {session.sharedProcess
              ? `${String(session.pid)} (${agentCliName(session.backend)}'s shared server)`
              : session.registered
                ? String(session.pid)
                : `${String(session.pid)} (pty; no record yet)`}
          </span>
        </Fact>
        <Fact label="Started">
          <span className="text-[11px] text-fg-muted">
            {session.startedAtMs === null ? (
              <Unknown>not recorded</Unknown>
            ) : (
              <span title={formatMoment(session.startedAtMs)}>
                {formatAge(session.startedAtMs)} ago
              </span>
            )}
          </span>
        </Fact>
        {session.version !== null && (
          <Fact label={agentCliName(session.backend)}>
            <span className="font-mono text-[11px] text-fg-muted">
              {session.version}
            </span>
          </Fact>
        )}
        {session.claudeSessionId !== null && (
          <Fact label="Conversation">
            <span className="truncate font-mono text-[11px] text-fg-muted">
              {session.claudeSessionId}
            </span>
          </Fact>
        )}
      </Facts>

      {record?.launchedAs !== undefined && (
        <Group label="Launched as">
          <LaunchedAsList
            record={record}
            launched={record.launchedAs}
            profileNames={profileNames}
          />
        </Group>
      )}

      {record !== null && record.argv.length > 0 && (
        <Group label={record.launchedAs === undefined ? "Launched as" : "Command line"}>
          {/* Wrapped rather than scrolled, and `wrap-anywhere` because an argv
              is mostly one unbreakable Windows path: with `overflow-x-auto`
              alone a 171px pane got a tall wrapped block *and* a horizontal
              scrollbar under it, which is both degradations at once. */}
          <pre className="rounded-raised border border-border bg-surface-raised px-3 py-2 font-mono text-[11px] leading-[1.7] wrap-anywhere whitespace-pre-wrap text-fg-muted select-text">
            {record.argv.join(" ")}
          </pre>
        </Group>
      )}

      {hostSessionId === null ? (
        <Group label="What Floti knows">
          <p className="text-[11.5px] leading-[1.6] text-fg-subtle">
            {session.background === null
              ? "Floti did not start this session, so it has no branch, no profile, no argv, no process tree and no ports for it."
              : "This session runs in the background, with no terminal of its own. Open shows it in a tab here; Stop ends it and keeps its conversation."}{" "}
            Everything above is what the agent recorded about it, and that is
            the whole of what is knowable from here.
          </p>
        </Group>
      ) : (
        <>
          <Ports resources={resources} />
          <Tree resources={resources} />
        </>
      )}
    </div>
  );
}

function StateChip({
  state,
  waitingFor,
  message,
}: {
  state: SessionState;
  waitingFor: string | null;
  message: string | null;
}): JSX.Element {
  const TONE: Record<SessionState, string> = {
    busy: "border-accent/40 text-accent-text",
    waiting: "border-warn/40 text-warn",
    shell: "border-success/40 text-success",
    idle: "border-success/40 text-success",
    running: "border-success/40 text-success",
    ended: "border-border-strong text-fg-muted",
    failed: "border-danger/40 text-danger",
    error: "border-danger/40 text-danger",
  };
  return (
    <span
      data-session-state-chip={state}
      title={
        message !== null
          ? `Error: ${message}`
          : waitingFor === null
            ? undefined
            : `Waiting: ${waitingFor}`
      }
      className={cn(
        "shrink-0 rounded-full border px-2.5 py-0.5 text-[10px] whitespace-nowrap",
        TONE[state],
      )}
    >
      {SESSION_STATE_LABEL[state]}
      {waitingFor === null ? "" : ` · ${waitingFor}`}
    </span>
  );
}

/**
 * The two-column fact grid, measured against **this pane** and not the window.
 *
 * DESIGN.md's pane-header rule, at the second surface it applies to: a pane is
 * the workspace half of a split, so a `sm:` media query is a question about the
 * wrong box. Measured in `sessions-pane-dark.png` before this was a container
 * query - a 900px window put the pane in 175px and `sm:` was still true, so
 * "Working directory" and "Branch" sat side by side in 87px each and the path
 * rendered as `C:\Users…`. 420px is where two columns of a path and a branch
 * stop being two truncations.
 */
/** The file name of the agent file a session was composed from, or null for none. */
function agentFileName(record: SessionRecord | null): string | null {
  const file = record?.launchedAs?.agentFile ?? null;
  if (file === null) return null;
  return file.split(/[\\/]/).filter((part) => part !== "").at(-1) ?? file;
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
}: {
  record: SessionRecord;
  launched: LaunchedAs;
  profileNames: ReadonlyMap<number, string> | undefined;
}): JSX.Element {
  const agent = agentOf(record);
  const startedAt = Date.parse(record.startedAt);
  const at = Number.isNaN(startedAt)
    ? null
    : new Date(startedAt).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
  const profileId = record.profileId ?? null;
  const profile =
    profileId === null ? "none" : (profileNames?.get(profileId) ?? "a profile that is gone");
  const rules = [
    launched.tools.join(", "),
    launched.allowedTools.length > 0 ? `allowed ${launched.allowedTools.join(", ")}` : "",
    launched.disallowedTools.length > 0 ? `disallowed ${launched.disallowedTools.join(", ")}` : "",
  ].filter((part) => part !== "");
  const rows: [string, ReactNode, boolean][] = [
    [
      "Agent",
      agent === undefined ? (
        "none"
      ) : (
        <>
          {agent}
          {launched.agentFile !== null && (
            <>
              , composed from <span className="font-mono">{launched.agentFile}</span>
              {at !== null && ` as it was at ${at}`}
            </>
          )}
        </>
      ),
      false,
    ],
    ["Profile", profile, false],
    ["Model · effort", `${launched.model ?? "default"} · ${launched.effort ?? "default"}`, true],
    [
      "Permissions",
      record.permissionMode === undefined ? "Default" : PERMISSION_WORDS[record.permissionMode],
      false,
    ],
    ["Tools", rules.length === 0 ? "none" : rules.join(" · "), true],
    ["Worktree", launched.worktree ? "an agent worktree Floti made for it" : "none, the folder itself", false],
  ];
  return (
    <dl data-launched-as className="grid grid-cols-[130px_minmax(0,1fr)] gap-x-3 gap-y-1 text-[12px]">
      {rows.map(([label, value, mono]) => (
        <div key={label} className="contents">
          <dt className="text-fg-subtle">{label}</dt>
          <dd
            data-launched={label}
            className={cn("min-w-0 wrap-anywhere text-fg", mono && "font-mono text-[11.5px]")}
          >
            {value}
          </dd>
        </div>
      ))}
    </dl>
  );
}

function Facts({ children }: { children: ReactNode }): JSX.Element {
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
      <dt className="text-[10px] font-semibold tracking-[.07em] text-fg-subtle uppercase">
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
      <h3 className="text-[10px] font-semibold tracking-[.07em] text-fg-subtle uppercase">
        {label}
      </h3>
      {children}
    </section>
  );
}

/** Floti has nothing to say here, and says that rather than painting a zero. */
function Unknown({ children }: { children: ReactNode }): JSX.Element {
  return <span className="text-[11px] text-fg-subtle italic">{children}</span>;
}

function describePort(port: SessionPort): string {
  const where =
    port.addresses.length === 0
      ? "address not recorded"
      : port.addresses.join(", ");
  return `${String(port.port)} - ${port.process} (pid ${String(port.pid)}) on ${where}`;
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
}: {
  resources: SessionResources | null;
}): JSX.Element {
  return (
    <Group label="Listening ports">
      {resources === null || resources.ports === null ? (
        // Not an empty list. "The socket query could not run" and "this session
        // is listening on nothing" are different claims, and only one of them
        // is something to act on.
        <p data-ports-unknown className="text-[11.5px] text-fg-subtle">
          <Unknown>Unknown</Unknown> - Floti could not read the machine&rsquo;s
          listening sockets on the last pass.
        </p>
      ) : resources.ports.length === 0 ? (
        <p className="text-[11.5px] text-fg-subtle">
          Nothing in this session&rsquo;s process tree is listening.
        </p>
      ) : (
        <ul className="flex flex-col gap-1">
          {resources.ports.map((port) => (
            <li
              key={`${String(port.pid)}:${String(port.port)}`}
              data-session-port={port.port}
              className="flex min-w-0 items-center gap-2 rounded-well bg-surface-raised px-2.5 py-1"
            >
              <PlugIcon
                width={11}
                height={11}
                className="shrink-0 text-accent"
              />
              <span className="shrink-0 font-mono text-[11.5px] tabular-nums text-fg">
                {port.port}
              </span>
              <span className="min-w-0 flex-1 truncate font-mono text-[10.5px] text-fg-muted">
                {port.process}
                <span className="text-fg-subtle"> · {String(port.pid)}</span>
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
            </li>
          ))}
        </ul>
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
      <Group label="Process tree">
        <p
          data-tree-unknown
          className="text-[11.5px] leading-[1.6] text-fg-subtle"
        >
          <Unknown>Unknown</Unknown> - Floti could not enumerate the
          machine&rsquo;s processes on the last pass. This is not the same as
          the session having no children.
        </p>
      </Group>
    );
  }

  if (!resources.rootSeen) {
    return (
      <Group label="Process tree">
        <p className="text-[11.5px] leading-[1.6] text-fg-subtle">
          The session&rsquo;s own process was not in the last pass, so it has
          exited since Floti last looked.
        </p>
      </Group>
    );
  }

  const children = resources.processes.filter((process) => process.depth > 0);

  return (
    <Group label="Process tree">
      {children.length === 0 ? (
        <p className="text-[11.5px] text-fg-subtle">
          Nothing but the session itself was running when Floti last looked.
        </p>
      ) : (
        <ul data-session-tree className="flex flex-col">
          {resources.processes.map((process) => (
            <TreeRow key={process.pid} process={process} />
          ))}
        </ul>
      )}
      <p className="text-[10.5px] leading-[1.6] text-fg-subtle">
        Sampled every {PASS_SECONDS}s while this pane is open, so a child that
        started and finished between two passes was never here.
        {resources.opaque > 0 && (
          <>
            {" "}
            {resources.opaque} of {resources.processes.length}{" "}
            {resources.opaque === 1 ? "process" : "processes"} would not give up
            a command line; Floti assumes no elevation and reports that as
            unknown rather than as nothing.
          </>
        )}
      </p>
    </Group>
  );
}

function TreeRow({ process }: { process: SessionProcess }): JSX.Element {
  return (
    <li
      data-tree-pid={process.pid}
      className="flex min-w-0 items-baseline gap-2 rounded-well px-1.5 py-[3px] hover:bg-hover"
      // Indented by depth rather than nested, because a list of twelve
      // processes six deep in nested `<ul>`s spends most of its width on
      // structure that a 12px step already says.
      style={{ paddingLeft: `${String(6 + process.depth * 12)}px` }}
      title={
        process.commandLine ??
        "The command line was not readable for this process."
      }
    >
      <span className="shrink-0 font-mono text-[11px] text-fg">
        {process.name}
      </span>
      <span className="shrink-0 font-mono text-[10px] tabular-nums text-fg-subtle">
        {process.pid}
      </span>
      {process.ports !== null && process.ports.length > 0 && (
        <span className="shrink-0 font-mono text-[10px] tabular-nums text-accent-text">
          :{process.ports.join(" :")}
        </span>
      )}
      <span
        className={cn(
          "min-w-0 flex-1 truncate font-mono text-[10.5px]",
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
