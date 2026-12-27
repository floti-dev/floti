import type * as P from "../../../../shared/host/protocol";
import { describe, expect, it } from "vitest";
import {
  FakeConnection,
  reconnectingReach,
} from "../../../../../test/fake-connection";
import {
  RECONNECT_FIRST_MS,
  RECONNECT_MOST_MS,
} from "../../../../shared/host/reconnect";
import type { RemoteHostStates } from "../../../../shared/ipc";
import { createRemoteHosts, type RemoteHostsDeps } from "./remoteHosts";

function record(
  id: number,
  name: string,
  cwd: string,
  status: P.SessionRecord["status"] = "running",
): P.SessionRecord {
  return {
    id,
    name,
    label: null,
    cwd,
    branch: null,
    projectPath: null,
    profileId: null,
    argv: [],
    conversationId: null,
    backend: "claude-code",
    status,
    startedAt: "2026-11-03T09:00:00.000Z",
    endedAt: null,
    durationMs: null,
    exitCode: null,
  };
}

/** A host that lists `rows` as its sessions. */
function hostListing(rows: P.SessionRecord[]): FakeConnection {
  return new FakeConnection().answer("session:list", () => rows);
}

/**
 * The window's view of every remote host, with main played by the test: it
 * says where each host stands, and each host's page link is a fake the test
 * connects and loses.
 */
function world(hosts: Record<string, FakeConnection>) {
  let changed: (states: RemoteHostStates) => void = () => undefined;
  const links = new Map<string, ReturnType<typeof reconnectingReach>>();
  const opened: string[] = [];
  // The page's clock, stepped by the test: nothing here waits on time.
  let clock = 0;
  const timers = new Map<number, { run: () => void; ms: number }>();
  let nextTimer = 1;
  const deps: RemoteHostsDeps = {
    now: () => clock,
    setInterval: (run, ms) => {
      const id = nextTimer++;
      timers.set(id, { run, ms });
      return id;
    },
    clearInterval: (timer) => void timers.delete(timer as number),
    bridge: {
      invoke: (() =>
        Promise.resolve({})) as unknown as RemoteHostsDeps["bridge"]["invoke"],
      send: () => undefined,
      on: ((channel: string, listener: (states: RemoteHostStates) => void) => {
        if (channel === "remoteHosts:changed") changed = listener;
        return () => undefined;
      }) as RemoteHostsDeps["bridge"]["on"],
    },
    log: () => undefined,
    pageLink: (id) => {
      const first = hosts[id];
      if (first === undefined) throw new Error(`no host ${id} in this test`);
      const link = reconnectingReach(first);
      const connection = link.connection.bind(link);
      link.connection = () => {
        opened.push(id);
        return connection();
      };
      links.set(id, link);
      return link;
    },
  };
  const store = createRemoteHosts(deps);
  let renders = 0;
  store.subscribe(() => (renders += 1));
  return {
    store,
    opened,
    link: (id: string) => {
      const link = links.get(id);
      if (link === undefined) throw new Error(`no link to ${id}`);
      return link;
    },
    tell: (states: RemoteHostStates) => changed(states),
    renders: () => renders,
    /** Moves the page's clock on by `ms`. */
    step: (ms: number) => void (clock += ms),
    /** Every repeating timer running now, by how often it repeats. */
    timers: () => [...timers.values()],
    /** Runs every repeating timer once, as each comes due. */
    tick: () => {
      for (const timer of [...timers.values()]) timer.run();
    },
  };
}

const settle = async (): Promise<void> => {
  for (let i = 0; i < 10; i += 1) await Promise.resolve();
};

describe("the window’s view of hosts on other computers", () => {
  it("S8: lists each connected host’s running sessions under it, and a host that cannot be reached holds up none", async () => {
    const build = hostListing([
      record(4, "deploy", "/srv/app"),
      record(5, "old", "/srv/app", "exited"),
    ]);
    const lab = hostListing([record(4, "notebook", "/home/me/lab")]);
    const w = world({ "h-build": build, "h-lab": lab });

    w.tell({
      "h-build": { state: "connected" },
      "h-far": { state: "retrying" },
      "h-lab": { state: "connected" },
      "h-new": { state: "keyChanged" },
    });
    await settle();

    // Only the connected hosts are reached; the window never asks main to try the others.
    expect(w.opened.sort()).toEqual(["h-build", "h-lab"]);
    const view = w.store.get();
    expect(view["h-build"]?.sessions).toEqual([
      {
        key: "h-build:4",
        name: "deploy",
        backend: "claude-code",
        cwd: "/srv/app",
        state: "running",
      },
    ]);
    // Ids repeat across hosts; the keys never do.
    expect(view["h-lab"]?.sessions).toEqual([
      {
        key: "h-lab:4",
        name: "notebook",
        backend: "claude-code",
        cwd: "/home/me/lab",
        state: "running",
      },
    ]);
    expect(view["h-far"]).toEqual({
      connection: { state: "retrying" },
      sessions: [],
      roundTripMs: null,
      resources: new Map(),
    });
    expect(view["h-new"]?.connection).toEqual({ state: "keyChanged" });

    // Activity there changes a row's state; a session ended there leaves the list.
    build.snapshot("session:activity", [
      { id: 4, activity: "waiting" },
    ] as never);
    await settle();
    expect(w.store.get()["h-build"]?.sessions[0]?.state).toBe("waiting");
    build.answer("session:list", () => [
      record(4, "deploy", "/srv/app", "exited"),
    ]);
    build.push("session:exit", { id: 4 } as never);
    await settle();
    expect(w.store.get()["h-build"]?.sessions).toEqual([]);
  });

  it("carries the title a remote session's agent gave it, and the new one once the activity moves after it is set", async () => {
    const rows = [
      { ...record(4, "deploy", "/srv/app"), title: "Fix the login form" },
      record(5, "notes", "/srv/app"),
    ];
    const build = hostListing(rows);
    const w = world({ "h-build": build });
    w.tell({ "h-build": { state: "connected" } });
    await settle();
    expect(w.store.get()["h-build"]?.sessions).toEqual([
      {
        key: "h-build:4",
        name: "deploy",
        title: "Fix the login form",
        backend: "claude-code",
        cwd: "/srv/app",
        state: "running",
      },
      {
        key: "h-build:5",
        name: "notes",
        backend: "claude-code",
        cwd: "/srv/app",
        state: "running",
      },
    ]);

    // The agent titles its session again: the host moves the activity, and the window lists again.
    rows[0] = { ...rows[0]!, title: "Login form: tests" };
    const quiet = { waitingFor: null, message: null, conversationId: null };
    build.push("session:activity", [
      { id: 4, activity: "busy", ...quiet },
      { id: 5, activity: "idle", ...quiet },
    ]);
    await settle();
    expect(
      w.store.get()["h-build"]?.sessions.map((row) => row.title ?? null),
    ).toEqual(["Login form: tests", null]);

    // The first is done but for the one it started, which works on.
    rows[1] = { ...rows[1]!, parentId: 4 };
    build.push("session:activity", [
      { id: 4, activity: "idle", ...quiet },
      { id: 5, activity: "busy", ...quiet },
    ]);
    await settle();
    expect(
      w.store.get()["h-build"]?.sessions.map((row) => row.state),
    ).toEqual(["pending", "busy"]);
  });

  it("S9: a host that drops keeps its rows as not connected, and they come back live once it is reachable again", async () => {
    const first = hostListing([record(4, "deploy", "/srv/app")]);
    const w = world({ "h-build": first });
    w.tell({ "h-build": { state: "connected" } });
    await settle();
    expect(w.store.get()["h-build"]?.sessions).toHaveLength(1);

    // The ssh process ends: main says the host is retrying, and the window's connection ends with it.
    w.link("h-build").lose({ planned: false, restarts: false });
    w.tell({ "h-build": { state: "retrying" } });
    await settle();
    const dropped = w.store.get()["h-build"];
    expect(dropped?.connection).toEqual({ state: "retrying" });
    // Still running there: kept, for the pane to dim, never shown as stopped or lost.
    expect(dropped?.sessions).toEqual([
      {
        key: "h-build:4",
        name: "deploy",
        backend: "claude-code",
        cwd: "/srv/app",
        state: "running",
      },
    ]);
    expect(dropped?.roundTripMs).toBeNull();

    // Main reaches it again: the window connects again and lists what runs there now.
    const second = hostListing([
      record(4, "deploy", "/srv/app"),
      record(6, "tests", "/srv/app"),
    ]);
    w.tell({ "h-build": { state: "connected" } });
    await w.link("h-build").reconnect(second);
    await settle();
    expect(w.store.get()["h-build"]?.sessions.map((row) => row.key)).toEqual([
      "h-build:4",
      "h-build:6",
    ]);
    // Nothing the window did asked a session to end, on either connection: it listed and timed.
    for (const connection of [first, second]) {
      expect(
        [...new Set(connection.sent.map((request) => request.channel))].sort(),
      ).toEqual(["host:ping", "session:list"]);
    }
  });

  it("S8: Reconnect now asks main to try that host at once and the window’s own link to drop its wait, and asks the host nothing", async () => {
    const invoked: Array<{ channel: string; payload: unknown }> = [];
    const build = hostListing([record(4, "deploy", "/srv/app")]);
    let changed: (states: RemoteHostStates) => void = () => undefined;
    const reconnects: string[] = [];
    const store = createRemoteHosts({
      bridge: {
        invoke: ((channel: string, payload: unknown) => {
          invoked.push({ channel, payload });
          return Promise.resolve(
            channel === "remoteHosts:read" ? {} : undefined,
          );
        }) as unknown as RemoteHostsDeps["bridge"]["invoke"],
        send: () => undefined,
        on: ((
          channel: string,
          listener: (states: RemoteHostStates) => void,
        ) => {
          if (channel === "remoteHosts:changed") changed = listener;
          return () => undefined;
        }) as RemoteHostsDeps["bridge"]["on"],
      },
      log: () => undefined,
      pageLink: (id) => ({
        ...reconnectingReach(build),
        reconnectNow: () => reconnects.push(id),
      }),
    });
    store.subscribe(() => undefined);
    changed({ "h-build": { state: "connected" } });
    await settle();
    const sentBefore = build.sent.length;
    changed({
      "h-build": {
        state: "failed",
        lastLine:
          "ssh: connect to host build-box port 22: Connection timed out",
      },
    });

    store.reconnect("h-build");
    await settle();
    expect(
      invoked.filter((call) => call.channel === "remoteHosts:reconnect"),
    ).toEqual([
      { channel: "remoteHosts:reconnect", payload: { id: "h-build" } },
    ]);
    expect(reconnects).toEqual(["h-build"]);
    expect(build.sent.length).toBe(sentBefore);
  });

  it("S11: times the window's connection to each connected host at once and every five seconds, one ping at a time, and has none while it is not connected", async () => {
    const build = hostListing([]);
    let answer: () => void = () => undefined;
    build.answer("host:ping", () => null);
    const w = world({ "h-build": build });
    // Each ping is answered when the test says, as the host's reply arrives.
    const request = build.request.bind(build);
    build.request = ((channel: string, payload: unknown) => {
      if (channel !== "host:ping")
        return request(channel as never, payload as never);
      build.sent.push({ channel, payload });
      return new Promise((done) => (answer = () => done(null as never)));
    }) as typeof build.request;

    w.tell({ "h-build": { state: "connected" } });
    await settle();
    expect(w.timers().map((timer) => timer.ms)).toEqual([5_000]);
    expect(build.payloads("host:ping")).toHaveLength(1);
    expect(w.store.get()["h-build"]?.roundTripMs).toBeNull();

    w.step(42);
    answer();
    await settle();
    expect(w.store.get()["h-build"]?.roundTripMs).toBe(42);

    // Every five seconds again; one still waiting is not asked a second time.
    w.tick();
    w.tick();
    expect(build.payloads("host:ping")).toHaveLength(2);
    w.step(7);
    answer();
    await settle();
    expect(w.store.get()["h-build"]?.roundTripMs).toBe(7);

    // Dropped: no round trip, and no more pings.
    w.link("h-build").lose({ planned: false, restarts: false });
    w.tell({ "h-build": { state: "retrying" } });
    await settle();
    expect(w.store.get()["h-build"]?.roundTripMs).toBeNull();
    expect(w.timers()).toEqual([]);
  });

  it("S1: a connected host's processes and ports reach the window from its own pass, while something looks at it and at no other", async () => {
    const build = hostListing([record(4, "deploy", "/srv/app")]);
    const other = hostListing([]);
    const w = world({ "h-build": build, "h-other": other });
    w.tell({
      "h-build": { state: "connected" },
      "h-other": { state: "connected" },
    });
    await settle();
    expect(build.payloads("sessions:watch")).toEqual([]);

    w.store.watch("h-build", true);
    await settle();
    expect(other.payloads("sessions:watch")).toEqual([]);
    expect(build.payloads("sessions:watch")).toEqual([{ watching: true }]);
    build.snapshot("sessions:resources", [
      {
        id: 4,
        rootPid: 10,
        processes: [],
        rootSeen: true,
        ports: [
          { port: 5173, pid: 11, process: "node", addresses: ["127.0.0.1"] },
        ],
        opaque: 0,
        atMs: 1,
      },
    ]);
    await settle();
    expect(w.store.get()["h-build"]?.resources.get(4)?.ports).toEqual([
      { port: 5173, pid: 11, process: "node", addresses: ["127.0.0.1"] },
    ]);

    w.store.watch("h-build", false);
    await settle();
    expect(build.payloads("sessions:watch")).toEqual([
      { watching: true },
      { watching: false },
    ]);
  });
});

describe("the window's own connection ending while main's stays up", () => {
  /** A host that has said nothing yet over the window's connection, until the test has it answer. */
  function quietHost() {
    const answers: Array<() => void> = [];
    const connection = new FakeConnection();
    connection.request = (() =>
      new Promise((resolve) =>
        answers.push(() => resolve([] as never)),
      )) as typeof connection.request;
    return {
      connection,
      /** The host answers everything asked of it so far. */
      answer: () => {
        for (const answer of answers.splice(0)) answer();
      },
    };
  }

  /** The window's view of one host, over a page link whose every connect the test settles. */
  function dropWorld() {
    let changed: (states: RemoteHostStates) => void = () => undefined;
    const timers = new Map<number, { run: () => void; ms: number }>();
    let next = 1;
    const tries: Array<{
      resolve: (connection: FakeConnection) => void;
      reject: (error: Error) => void;
    }> = [];
    let attempt: Promise<never> | null = null;
    const connected: Array<(connection: never) => void> = [];
    const ended: Array<(end: { planned: boolean; restarts: boolean }) => void> =
      [];
    const store = createRemoteHosts({
      bridge: {
        invoke: (() =>
          Promise.resolve({})) as unknown as RemoteHostsDeps["bridge"]["invoke"],
        send: () => undefined,
        on: ((
          channel: string,
          listener: (states: RemoteHostStates) => void,
        ) => {
          if (channel === "remoteHosts:changed") changed = listener;
          return () => undefined;
        }) as RemoteHostsDeps["bridge"]["on"],
      },
      log: () => undefined,
      setInterval: () => 0,
      clearInterval: () => undefined,
      setTimeout: (run, ms) => {
        timers.set(next, { run, ms });
        return next++;
      },
      clearTimeout: (timer) => void timers.delete(timer as number),
      // Every caller joins the one attempt, as the page's link has it.
      pageLink: () => ({
        connection: () =>
          (attempt ??= new Promise<FakeConnection>((resolve, reject) =>
            tries.push({ resolve, reject }),
          ).then(
            (connection) => {
              for (const listener of connected)
                listener(connection.asConnection() as never);
              return connection.asConnection() as never;
            },
            (error: unknown) => {
              attempt = null;
              throw error;
            },
          )),
        onConnected: (listener) => void connected.push(listener as never),
        onEnded: (listener) => void ended.push(listener),
      }),
    });
    store.subscribe(() => undefined);
    const tell = (states: RemoteHostStates): void => changed(states);
    return {
      store,
      tries,
      tell,
      up: () => tell({ "h-build": { state: "connected" } }),
      waits: () => [...timers.values()].map((timer) => timer.ms),
      fire: () => {
        const due = [...timers.values()];
        timers.clear();
        for (const timer of due) timer.run();
      },
      /** The host's side ends the window's connection. */
      drop: (connection: FakeConnection, planned = false) => {
        attempt = null;
        connection.close();
        for (const listener of ended) listener({ planned, restarts: false });
      },
    };
  }

  it("connects again by itself after a wait, once, though main tells of its hosts again meanwhile", async () => {
    const w = dropWorld();
    w.up();
    const first = quietHost();
    w.tries[0]?.resolve(first.connection);
    await settle();
    first.answer();
    await settle();

    w.drop(first.connection);
    await settle();
    expect(w.waits()).toEqual([RECONNECT_FIRST_MS]);
    // Another host's news neither cuts the wait short nor adds a try.
    w.tell({
      "h-build": { state: "connected" },
      "h-far": { state: "retrying" },
    });
    expect(w.tries).toHaveLength(1);

    w.fire();
    expect(w.tries).toHaveLength(2);
    // On its way: nothing starts another.
    w.up();
    w.store.reconnect("h-build");
    void w.store.connection("h-build");
    expect(w.tries).toHaveLength(2);
    expect(w.waits()).toEqual([]);
    w.tries[1]?.resolve(quietHost().connection);
    await settle();
    expect(w.waits()).toEqual([]);
  });

  it("waits longer after each connection that fails or ends before the host answers, up to the most, and starts over once it has answered", async () => {
    const w = dropWorld();
    w.up();
    const waits: number[] = [];
    for (let tries = 0; tries < 8; tries += 1) {
      if (tries % 2 === 0) w.tries.at(-1)?.reject(new Error("no bridge"));
      else {
        // Opens, and ends at once.
        const brief = quietHost();
        w.tries.at(-1)?.resolve(brief.connection);
        await settle();
        w.drop(brief.connection);
      }
      await settle();
      expect(w.waits()).toHaveLength(1);
      waits.push(w.waits()[0]!);
      w.fire();
    }
    expect(waits).toEqual([
      ...[1, 2, 4, 8, 16, 32].map((times) => RECONNECT_FIRST_MS * times),
      RECONNECT_MOST_MS,
      RECONNECT_MOST_MS,
    ]);

    const steady = quietHost();
    w.tries.at(-1)?.resolve(steady.connection);
    await settle();
    steady.answer();
    await settle();
    w.drop(steady.connection);
    expect(w.waits()).toEqual([RECONNECT_FIRST_MS]);
  });

  it.each<[string, RemoteHostStates]>([
    ["main's own link drops", { "h-build": { state: "retrying" } }],
    ["the host is removed", {}],
  ])(
    "stops waiting when %s, and connects at once when main is connected again",
    async (_when, states) => {
      const w = dropWorld();
      w.up();
      const first = quietHost();
      w.tries[0]?.resolve(first.connection);
      await settle();
      w.drop(first.connection);
      expect(w.waits()).toHaveLength(1);
      w.tell(states);
      expect(w.waits()).toEqual([]);
      expect(w.tries).toHaveLength(1);
      w.up();
      expect(w.tries).toHaveLength(2);
    },
  );

  it("does not connect again after main ended it on purpose, or once main says the host is not connected", async () => {
    const w = dropWorld();
    w.up();
    const first = quietHost();
    w.tries[0]?.resolve(first.connection);
    await settle();
    w.drop(first.connection, true);
    expect(w.waits()).toEqual([]);

    const other = dropWorld();
    other.up();
    other.tell({ "h-build": { state: "retrying" } });
    other.tries[0]?.reject(new Error("build-box is not connected."));
    await settle();
    expect(other.waits()).toEqual([]);
  });

  it("Reconnect now tries at once from the wait, and the next wait is the first again", async () => {
    const w = dropWorld();
    w.up();
    for (let tries = 0; tries < 3; tries += 1) {
      w.tries.at(-1)?.reject(new Error("no bridge"));
      await settle();
      if (tries < 2) w.fire();
    }
    expect(w.waits()).toEqual([RECONNECT_FIRST_MS * 4]);
    w.store.reconnect("h-build");
    expect(w.tries).toHaveLength(4);
    expect(w.waits()).toEqual([]);
    w.tries.at(-1)?.reject(new Error("no bridge"));
    await settle();
    expect(w.waits()).toEqual([RECONNECT_FIRST_MS]);
  });
});
