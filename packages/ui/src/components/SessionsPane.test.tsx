import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type {
  LiveSession,
  SessionProcess,
  SessionRecord,
  SessionResources,
} from "@floti/core";
import { liveSessionId } from "@floti/core/types";
import {
  SessionsPane,
  type SessionsPaneHost,
  type SessionsPaneProps,
} from "./SessionsPane";
import { expectOnThePane } from "./page.testkit";

function live(
  over: Partial<LiveSession> & Pick<LiveSession, "pid">,
): LiveSession {
  return {
    hostSessionId: null,
    registered: true,
    cwd: null,
    name: null,
    activity: "idle",
    waitingFor: null,
    message: null,
    statusSinceMs: null,
    version: "2.1.999",
    entrypoint: "cli",
    startedAtMs: Date.now() - 60_000,
    claudeSessionId: null,
    backend: "claude-code",
    background: null,
    key: String(over.pid),
    sharedProcess: false,
    detailsPending: false,
    ...over,
  };
}

function row(id: number, name: string, cwd: string): SessionRecord {
  return {
    id,
    name,
    label: null,
    cwd,
    branch: "main",
    projectPath: cwd,
    profileId: null,
    argv: ["-n", name],
    claudeSessionId: null,
    status: "running",
    startedAt: new Date().toISOString(),
    endedAt: null,
    durationMs: null,
    exitCode: null,
  };
}

function proc(
  pid: number,
  parentPid: number,
  name: string,
  depth: number,
  ports: number[] | null = [],
): SessionProcess {
  return { pid, parentPid, name, commandLine: `${name} --flag`, depth, ports };
}

const SHOP = live({
  hostSessionId: 1,
  pid: 4100,
  cwd: "C:\\work\\shop",
  name: "shop",
});
const DOCS = live({
  hostSessionId: 2,
  pid: 4200,
  cwd: "C:\\work\\docs",
  name: "docs",
  activity: "busy",
});
const QUIET = live({
  hostSessionId: 3,
  pid: 4300,
  cwd: "C:\\work\\quiet",
  name: "quiet",
});
const OUTSIDE = live({
  pid: 5100,
  cwd: "C:\\work\\api",
  name: "terminal session",
  activity: "waiting",
  waitingFor: "dialog open",
});

const RESOURCES: [number, SessionResources][] = [
  [
    1,
    {
      id: 1,
      rootPid: 300,
      processes: [
        proc(300, 4, "cmd.exe", 0),
        proc(301, 300, "node.exe", 1, [5173]),
      ],
      rootSeen: true,
      ports: [
        { port: 5173, pid: 301, process: "node.exe", addresses: ["127.0.0.1"] },
      ],
      opaque: 0,
      atMs: 1_000,
    },
  ],
  [
    2,
    {
      id: 2,
      rootPid: 400,
      processes: [
        proc(400, 4, "cmd.exe", 0),
        proc(401, 400, "python.exe", 1, [8000]),
      ],
      rootSeen: true,
      ports: [
        { port: 8000, pid: 401, process: "python.exe", addresses: ["0.0.0.0"] },
      ],
      opaque: 0,
      atMs: 1_000,
    },
  ],
  [
    3,
    {
      id: 3,
      rootPid: 500,
      processes: [proc(500, 4, "cmd.exe", 0)],
      rootSeen: true,
      ports: [],
      opaque: 0,
      atMs: 1_000,
    },
  ],
];

function renderPane(
  overrides: Partial<SessionsPaneProps> = {},
): SessionsPaneProps {
  const props: SessionsPaneProps = {
    sessions: [SHOP, DOCS, QUIET, OUTSIDE],
    readAtMs: Date.now(),
    records: new Map([
      [1, row(1, "shop", "C:\\work\\shop")],
      [2, row(2, "docs", "C:\\work\\docs")],
      [3, row(3, "quiet", "C:\\work\\quiet")],
    ]),
    resources: new Map(RESOURCES),
    selectedId: null,
    onSelect: vi.fn(),
    onOpenSession: vi.fn(),
    onReveal: vi.fn(),
    ...overrides,
  };
  render(<SessionsPane {...props} />);
  return props;
}

const items = (region: HTMLElement): string[] =>
  within(region)
    .queryAllByRole("listitem")
    .map((item) => item.textContent ?? "");

describe("SessionsPane", () => {
  it("shows a session whose program reports an error, with its message, and a reported block's kind", () => {
    const failing = live({
      hostSessionId: 1,
      pid: 4100,
      cwd: "C:\\work\\shop",
      name: "shop",
      registered: false,
      activity: "error",
      message: "build failed: 3 errors",
    });
    const asking = live({
      hostSessionId: 2,
      pid: 4200,
      cwd: "C:\\work\\docs",
      name: "docs",
      registered: false,
      activity: "waiting",
      waitingFor: "question",
    });
    renderPane({
      sessions: [failing, asking],
      selectedId: liveSessionId(failing),
    });
    const inDesktop = screen.getByRole("region", { name: "In Floti" });
    const [shop, docs] = within(inDesktop).getAllByRole("button");
    expect(shop?.textContent).toContain("build failed: 3 errors");
    expect(
      within(shop as HTMLElement).getByTitle("Error: build failed: 3 errors"),
    ).toBeDefined();
    expect(
      shop?.querySelector('[data-session-dot] [data-state-mark="error"]'),
    ).not.toBeNull();
    expect(within(docs as HTMLElement).getByTitle("Needs you: question")).toBeDefined();

    const chip = document.querySelector('[data-session-state-chip="error"]');
    expect(chip?.textContent).toBe("reports an error");
    expect(chip?.getAttribute("title")).toBe("Error: build failed: 3 errors");
  });

  it("says waiting of one that waits on its own work, and idle of one that is done", () => {
    const idle = (hostSessionId: number, name: string) =>
      live({ hostSessionId, pid: 4000 + hostSessionId, cwd: `C:\\work\\${name}`, name, activity: "idle" });
    const lead = idle(1, "lead");
    renderPane({
      sessions: [lead, idle(2, "docs")],
      pending: new Set([1]),
      selectedId: liveSessionId(lead),
    });
    const inDesktop = screen.getByRole("region", { name: "In Floti" });
    expect(
      within(inDesktop).getAllByRole("button").map((row) => row.getAttribute("data-session-state")),
    ).toEqual(["pending", "idle"]);
    expect(
      document.querySelector("[data-session-state-chip]")?.textContent,
    ).toBe("waiting");
  });

  it("lists Floti’s sessions and everything else on the machine apart, each with its own folder", async () => {
    const props = renderPane();
    const inDesktop = screen.getByRole("region", { name: "In Floti" });
    const elsewhere = screen.getByRole("region", {
      name: "Elsewhere on this PC",
    });

    const hosted = within(inDesktop).getAllByRole("button");
    expect(hosted).toHaveLength(3);
    for (const [i, session] of [SHOP, DOCS, QUIET].entries()) {
      expect(hosted[i]?.textContent).toContain(session.name);
      expect(hosted[i]?.textContent).toContain(session.cwd);
    }

    const outside = within(elsewhere).getByRole("button", {
      name: /^terminal session/,
    });
    expect(outside.textContent).toContain("C:\\work\\api");
    expect(
      within(inDesktop).queryByRole("button", { name: /^terminal session/ }),
    ).toBeNull();

    await userEvent.click(outside);
    expect(props.onSelect).toHaveBeenCalledWith(OUTSIDE);
  });

  it("shows a hosted session’s own children and ports, and nothing of another session’s", async () => {
    const props = renderPane({ selectedId: liveSessionId(SHOP) });
    expect(
      screen.getByRole("heading", { level: 2, name: "shop" }),
    ).toBeDefined();

    const tree = screen.getByRole("region", { name: "Process tree" });
    expect(items(tree)).toEqual([
      expect.stringMatching(/^cmd\.exe300/),
      expect.stringMatching(/^node\.exe301:5173/),
    ]);
    const ports = screen.getByRole("region", { name: "Listening ports" });
    expect(items(ports)).toHaveLength(1);
    expect(items(ports)[0]).toContain("5173");
    expect(items(ports)[0]).toContain("loopback");
    for (const text of [...items(tree), ...items(ports)]) {
      expect(text).not.toContain("python.exe");
      expect(text).not.toContain("8000");
    }

    await userEvent.click(
      screen.getByRole("button", { name: "Show the terminal" }),
    );
    expect(props.onOpenSession).toHaveBeenCalledWith(1);
  });

  it("says a session with no children is running nothing but itself, and draws no tree rows", () => {
    renderPane({ selectedId: liveSessionId(QUIET) });
    const tree = screen.getByRole("region", { name: "Process tree" });
    expect(items(tree)).toEqual([]);
    expect(tree.textContent).toContain(
      "Only the session itself was running",
    );
  });

  it("says unknown for both the tree and the ports when the machine could not be asked, never nothing", () => {
    const [, shop] = RESOURCES[0] as [number, SessionResources];
    renderPane({
      selectedId: liveSessionId(SHOP),
      resources: new Map([
        [1, { ...shop, processes: null, rootSeen: false, ports: null }],
      ]),
    });
    const tree = screen.getByRole("region", { name: "Process tree" });
    const ports = screen.getByRole("region", { name: "Listening ports" });
    expect(tree.textContent).toContain("Unknown");
    expect(tree.textContent).not.toContain("Nothing but the session itself");
    expect(ports.textContent).toContain("Unknown");
    expect(ports.textContent).not.toContain("is listening");
  });

  it("says unknown for the ports alone when only the socket query failed", () => {
    const [, shop] = RESOURCES[0] as [number, SessionResources];
    renderPane({
      selectedId: liveSessionId(SHOP),
      resources: new Map([
        [
          1,
          {
            ...shop,
            ports: null,
            processes: (shop.processes ?? []).map((p) => ({
              ...p,
              ports: null,
            })),
          },
        ],
      ]),
    });
    const tree = screen.getByRole("region", { name: "Process tree" });
    const ports = screen.getByRole("region", { name: "Listening ports" });
    expect(items(tree)).toHaveLength(2);
    expect(tree.textContent).not.toContain("Unknown");
    expect(ports.textContent).toContain("Unknown");
    expect(items(ports)).toEqual([]);
  });

  it("says what is knowable about a session Floti did not start, and no more", () => {
    renderPane({ selectedId: liveSessionId(OUTSIDE) });
    expect(
      screen.getByRole("heading", { level: 2, name: "terminal session" }),
    ).toBeDefined();
    expect(screen.getByRole("button", { name: "C:\\work\\api" })).toBeDefined();
    expect(
      screen.getByRole("region", { name: "Note" }).textContent,
    ).toContain("Started outside Floti.");
    expect(screen.queryByRole("region", { name: "Process tree" })).toBeNull();
    expect(
      screen.queryByRole("region", { name: "Listening ports" }),
    ).toBeNull();
    expect(
      screen.queryByRole("button", { name: "Show the terminal" }),
    ).toBeNull();
  });
});

describe("SessionsPane: sessions an agent's shared server holds", () => {
  const thread = (key: string, cwd: string | null): LiveSession =>
    live({
      pid: 21016,
      key,
      backend: "codex",
      cwd,
      sharedProcess: true,
      detailsPending: cwd === null,
      activity: null,
      version: "0.177.3",
    });
  const FIRST = thread("019f0001-aaaa-7000-8000-000000000001", "C:\\work\\api");
  const SECOND = thread("019f0001-aaaa-7000-8000-000000000002", null);

  it("tells two sessions on one process apart, and selects one by its key", async () => {
    const onSelect = vi.fn();
    renderPane({ sessions: [FIRST, SECOND], onSelect });
    const elsewhere = screen.getByRole("region", {
      name: "Elsewhere on this PC",
    });
    const rows = within(elsewhere).getAllByRole("button");
    expect(rows).toHaveLength(2);
    await userEvent.click(rows[1]!);
    expect(onSelect).toHaveBeenLastCalledWith(SECOND);
  });

  it("names the process as its agent's shared server and a folder not recorded yet", () => {
    renderPane({
      sessions: [FIRST, SECOND],
      selectedId: liveSessionId(SECOND),
    });
    expect(
      screen.getByRole("heading", { level: 2, name: "Codex session" }),
    ).toBeDefined();
    const pane = document.body.textContent ?? "";
    expect(pane).toContain("21016 (Codex's shared server)");
    expect(pane).toContain("not recorded until its first message");
    expect(screen.queryByRole("region", { name: "Process tree" })).toBeNull();
  });
});

describe("SessionsPane: a session its agent runs in the background", () => {
  const BACKGROUND = live({
    pid: 42852,
    cwd: "C:\\work\\survival",
    name: "survival-overhaul 3",
    background: { backend: "claude-code", jobId: "84fd6118", attached: false },
  });

  it("lists it as Background in its own group, not as outside Floti, and counts it apart", () => {
    renderPane({ sessions: [SHOP, OUTSIDE, BACKGROUND] });
    const group = screen.getByRole("region", { name: "In the background" });
    const row = within(group).getByRole("button", {
      name: /^survival-overhaul 3/,
    });
    expect(row.textContent).toContain("Background");
    expect(row.textContent).toContain("C:\\work\\survival");
    const elsewhere = screen.getByRole("region", {
      name: "Elsewhere on this PC",
    });
    expect(
      within(elsewhere).queryByRole("button", { name: /^survival-overhaul 3/ }),
    ).toBeNull();
    expect(
      screen.getByText(
        "1 session in Floti · 1 session in the background · 1 session outside Floti",
      ),
    ).toBeDefined();
  });

  it("says Background in its detail, with Open and Stop, each calling its action with the session", async () => {
    const onOpenBackground = vi.fn(() => Promise.resolve());
    const onStopBackground = vi.fn(() => Promise.resolve());
    renderPane({
      sessions: [SHOP, BACKGROUND],
      selectedId: liveSessionId(BACKGROUND),
      onOpenBackground,
      onStopBackground,
    });
    const origin = document.querySelector("[data-session-origin]");
    expect(origin?.textContent).toBe("Background");
    expect(
      screen.getByRole("region", { name: "Note" }).textContent,
    ).toContain("Only what the program recorded is known.");

    await userEvent.click(
      screen.getByRole("button", { name: "Open survival-overhaul 3" }),
    );
    expect(onOpenBackground).toHaveBeenCalledWith(BACKGROUND);
    await userEvent.click(
      screen.getByRole("button", { name: "Stop survival-overhaul 3" }),
    );
    expect(onStopBackground).toHaveBeenCalledWith(BACKGROUND);
  });

  it("says why a Stop failed, in the words it was refused with", async () => {
    renderPane({
      sessions: [BACKGROUND],
      selectedId: liveSessionId(BACKGROUND),
      onOpenBackground: () => Promise.resolve(),
      onStopBackground: () =>
        Promise.reject(new Error("No background session 84fd6118.")),
    });
    await userEvent.click(
      screen.getByRole("button", { name: "Stop survival-overhaul 3" }),
    );
    expect((await screen.findByRole("alert")).textContent).toBe(
      "No background session 84fd6118.",
    );
  });

  it("keeps outside Floti, and no Open or Stop, for a session somebody started in a terminal", () => {
    renderPane({
      selectedId: liveSessionId(OUTSIDE),
      onOpenBackground: () => Promise.resolve(),
      onStopBackground: () => Promise.resolve(),
    });
    expect(document.querySelector("[data-session-origin]")?.textContent).toBe(
      "outside Floti",
    );
    expect(screen.queryByRole("button", { name: /^Open terminal/ })).toBeNull();
    expect(screen.queryByRole("button", { name: /^Stop terminal/ })).toBeNull();
  });
});

describe("SessionsPane: what a session's agent says it is doing", () => {
  const TITLE = "Agents page: edit and delete agents";
  const titled = (id: number, name: string, cwd: string): SessionRecord => ({
    ...row(id, name, cwd),
    title: TITLE,
  });

  it("draws the title its agent gave a session beside its name, and none for a session not titled", () => {
    renderPane({
      records: new Map([
        [1, titled(1, "shop", "C:\\work\\shop")],
        [2, row(2, "docs", "C:\\work\\docs")],
        [3, row(3, "quiet", "C:\\work\\quiet")],
      ]),
    });
    const inDesktop = screen.getByRole("region", { name: "In Floti" });
    const [shop, docs] = within(inDesktop).getAllByRole("button");
    expect(shop?.querySelector("[data-session-title]")?.textContent).toBe(
      TITLE,
    );
    expect(shop?.textContent).toContain("shop");
    expect(shop?.getAttribute("title")).toContain(`shop: ${TITLE}`);
    expect(docs?.querySelector("[data-session-title]")).toBeNull();
  });

  it("shows the title in the selected session's detail", () => {
    renderPane({
      records: new Map([[1, titled(1, "shop", "C:\\work\\shop")]]),
      selectedId: liveSessionId(SHOP),
    });
    const detail = screen
      .getByRole("heading", { name: "shop" })
      .closest("div") as HTMLElement;
    expect(within(detail).getByText("Title")).toBeTruthy();
    expect(within(detail).getAllByText(TITLE).length).toBeGreaterThan(0);
  });

  it("draws the title on a session not open here and on a session of another computer", () => {
    renderPane({
      notOpenHere: [titled(2, "docs", "C:\\work\\docs")],
      remoteHosts: [
        {
          id: "h-build",
          name: "build-box",
          connected: true,
          sessions: [
            {
              key: "h-build:7",
              name: "deploy",
              title: "Ship the release notes",
              cwd: "/srv/infra",
              state: "busy",
            },
          ],
        },
      ],
    });
    const notHere = screen.getByRole("region", { name: "Not open here" });
    expect(notHere.querySelector("[data-session-title]")?.textContent).toBe(
      TITLE,
    );
    // The name stays the name: the title is drawn beside it, not in its place.
    expect(notHere.textContent).toContain("docs");
    const build = screen.getByRole("region", { name: "build-box" });
    expect(build.querySelector("[data-session-title]")?.textContent).toBe(
      "Ship the release notes",
    );
  });
});

describe("SessionsPane: the agent tag (A23, M15)", () => {
  const asLead = (id: number, name: string, cwd: string): SessionRecord => ({
    ...row(id, name, cwd),
    agent: "lead",
    launchedAs: {
      agentFile: "C:\\Users\\someone\\.config\\floti\\agents\\lead.md",
      model: "opus",
      effort: "high",
      allowedTools: [],
      disallowedTools: ["Edit", "Write", "NotebookEdit"],
      tools: ["floti-agents"],
      worktree: false,
    },
  });
  const records = new Map([
    [1, asLead(1, "shop", "C:\\work\\shop")],
    [2, row(2, "docs", "C:\\work\\docs")],
    [3, row(3, "quiet", "C:\\work\\quiet")],
  ]);

  it("draws the agent tag after the name on its row, and none for a session started as no agent", () => {
    renderPane({ records });
    const inDesktop = screen.getByRole("region", { name: "In Floti" });
    const [shop, docs] = within(inDesktop).getAllByRole("button");
    const tag = shop?.querySelector<HTMLElement>("[data-agent-tag]");
    expect(tag?.textContent).toBe("lead");
    expect(tag?.previousElementSibling?.textContent).toBe("shop");
    expect(docs?.querySelector("[data-agent-tag]")).toBeNull();
  });

  it("puts the tag after the name in the detail's header, before the state chip, and an Agent fact naming its file", () => {
    renderPane({ records, selectedId: liveSessionId(SHOP) });
    const heading = screen.getByRole("heading", { name: "shop" });
    const header = heading.closest("header") as HTMLElement;
    const tag = heading.nextElementSibling as HTMLElement;
    expect(tag.getAttribute("data-agent-tag")).toBe("lead");
    expect(tag.nextElementSibling?.hasAttribute("data-session-state-chip")).toBe(
      true,
    );
    expect(header.contains(tag)).toBe(true);

    const fact = document
      .querySelector("[data-session-agent]")
      ?.closest("div") as HTMLElement;
    const agent = fact.querySelector<HTMLElement>("[data-session-agent]");
    expect(agent?.querySelector("[data-agent-tag]")?.textContent).toBe("lead");
    const file = within(agent as HTMLElement).getByText("lead.md");
    expect(file.className).toContain("font-mono");
    expect(file.className).toContain("text-fg-subtle");
    // The argv it was launched with is still its own group.
    expect(screen.getByRole("region", { name: "Command line" })).toBeTruthy();
  });

  it("lists what it was launched with, as M15 does: agent and file, profile, model and effort, permissions, tools and worktree", () => {
    renderPane({ records, selectedId: liveSessionId(SHOP) });
    const launched = screen.getByRole("region", { name: "Launched as" });
    const value = (label: string): string =>
      launched.querySelector(`[data-launched="${label}"]`)?.textContent ?? "";
    expect(value("Role")).toMatch(
      /^lead, from C:\\Users\\someone\\\.config\\floti\\agents\\lead\.md as it was at /,
    );
    expect(value("Profile")).toBe("none");
    expect(value("Model · effort")).toBe("opus · high");
    expect(value("Permissions")).toBe("Default");
    expect(value("Tools")).toBe("floti-agents · disallowed Edit, Write, NotebookEdit");
    expect(value("Worktree")).toBe("none");
  });

  it("names no file for the host's built-in default, which has none", () => {
    const builtIn: SessionRecord = {
      ...asLead(1, "shop", "C:\\work\\shop"),
      agent: "default",
      launchedAs: { ...asLead(1, "shop", "C:\\work\\shop").launchedAs!, agentFile: null },
    };
    renderPane({ records: new Map([[1, builtIn]]), selectedId: liveSessionId(SHOP) });
    const agent = document.querySelector<HTMLElement>("[data-session-agent]");
    expect(agent?.textContent).toBe("default");
    expect(
      screen.getByRole("region", { name: "Launched as" }).querySelector('[data-launched="Role"]')
        ?.textContent,
    ).toBe("default");
  });

  it("has no Role fact for a session started as no agent", () => {
    renderPane({ records, selectedId: liveSessionId(DOCS) });
    expect(screen.queryByText("Role")).toBeNull();
    expect(
      screen
        .getByRole("heading", { name: "docs" })
        .closest("header")
        ?.querySelector("[data-agent-tag]"),
    ).toBeNull();
  });

  it("draws the tag on a session not open here and on a session of another computer", () => {
    renderPane({
      notOpenHere: [asLead(2, "docs", "C:\\work\\docs")],
      remoteHosts: [
        {
          id: "h-build",
          name: "build-box",
          connected: true,
          sessions: [
            {
              key: "h-build:7",
              name: "deploy",
              agent: "research-lead",
              cwd: "/srv/infra",
              state: "busy",
            },
          ],
        },
      ],
    });
    const notHere = screen.getByRole("region", { name: "Not open here" });
    expect(notHere.querySelector("[data-agent-tag]")?.textContent).toBe("lead");
    const build = screen.getByRole("region", { name: "build-box" });
    expect(build.querySelector("[data-agent-tag]")?.textContent).toBe(
      "research-lead",
    );
  });
});

describe("SessionsPane backends", () => {
  it("marks each session with its backend's brand mark, announced by name, and spells no backend in text", () => {
    renderPane({
      remoteHosts: [
        {
          id: "h-build",
          name: "build-box",
          connected: true,
          sessions: [
            {
              key: "h-build:7",
              name: "deploy",
              backend: "shell",
              cwd: "/srv/infra",
              state: "running",
            },
            {
              key: "h-build:8",
              name: "review",
              backend: "claude-code",
              cwd: "/srv/infra",
              state: "idle",
            },
            {
              key: "h-build:9",
              name: "port",
              backend: "codex",
              cwd: "/srv/infra",
              state: "idle",
            },
            {
              key: "h-build:10",
              name: "older",
              cwd: "/srv/infra",
              state: "idle",
            },
          ],
        },
      ],
    });
    const build = screen.getByRole("region", { name: "build-box" });
    const marks = Array.from(build.querySelectorAll("[data-session-backend]"));
    // One per session the host named a backend for: none for "older".
    expect(marks.map((each) => each.getAttribute("data-backend-mark"))).toEqual([
      "generic",
      "claude-code",
      "codex",
    ]);
    expect(marks.map((each) => each.getAttribute("aria-label"))).toEqual([
      "Plain tab",
      "Claude Code",
      "Codex",
    ]);
    expect(build.textContent).not.toContain("Plain tab");
    expect(build.textContent).not.toContain("Claude Code");
  });
});

describe("SessionsPane sessions not open here", () => {
  it("lists a session running in the host with no tab on this device as not open here, once, with Open and End", async () => {
    const onEndSession = vi.fn();
    const props = renderPane({
      notOpenHere: [row(2, "docs", "C:\\work\\docs")],
      onEndSession,
    });
    const notHere = screen.getByRole("region", { name: "Not open here" });
    expect(notHere.textContent).toContain("docs");
    expect(notHere.textContent).toContain("C:\\work\\docs");
    // Its dot is the registry's word on it, as on every other row.
    expect(
      notHere.querySelector('[data-session-dot] [data-state-mark="busy"]'),
    ).not.toBeNull();

    const inDesktop = screen.getByRole("region", { name: "In Floti" });
    expect(
      within(inDesktop)
        .getAllByRole("button")
        .map((button) => button.textContent),
    ).toEqual([
      expect.stringContaining("shop"),
      expect.stringContaining("quiet"),
    ]);

    await userEvent.click(
      within(notHere).getByRole("button", { name: "Open docs" }),
    );
    expect(props.onOpenSession).toHaveBeenCalledWith(2);
    await userEvent.click(
      within(notHere).getByRole("button", { name: "End docs" }),
    );
    expect(onEndSession).toHaveBeenCalledWith(2);
  });

  it("lists a session not open here before Claude Code has written its record, rather than saying nothing runs", () => {
    renderPane({
      sessions: [],
      notOpenHere: [row(4, "api", "C:\\work\\api")],
      onEndSession: vi.fn(),
    });
    expect(
      screen.getByRole("region", { name: "Not open here" }).textContent,
    ).toContain("api");
    expect(screen.queryByText("Nothing running")).toBeNull();
    expect(screen.getByText("No session is open here.")).toBeDefined();
  });

  it("draws no not-open-here heading when every session has a tab here, as with sessions in Floti itself", () => {
    renderPane();
    expect(screen.queryByRole("region", { name: "Not open here" })).toBeNull();
  });
});

describe("SessionsPane on its pane", () => {
  it("draws no island of its own, and its bar repeats no title the tab already says", () => {
    renderPane();
    expectOnThePane(document.body, "sessions");
    // Nothing picked is a real empty state, not a paragraph.
    expect(
      document.querySelector('[data-empty-state="sessions-detail"]'),
    ).not.toBeNull();
  });
});

describe("SessionsPane with nothing running", () => {
  it("says No sessions yet once, offers New session, and leaves the detail blank", async () => {
    const onNewSession = vi.fn();
    renderPane({ sessions: [], records: new Map(), onNewSession });
    const empty = document.querySelector(
      '[data-empty-state="sessions-list"]',
    ) as HTMLElement;
    expect(within(empty).getByText("No sessions yet")).toBeDefined();
    expect(screen.queryByText("Nothing running")).toBeNull();
    expect(
      document.querySelector('[data-empty-state="sessions-detail"]'),
    ).toBeNull();
    await userEvent.click(
      within(empty).getByRole("button", { name: "New session" }),
    );
    expect(onNewSession).toHaveBeenCalledOnce();
  });

  it("says it is reading, never No sessions yet, before the registry has answered", () => {
    renderPane({ sessions: [], records: new Map(), readAtMs: null });
    expect(document.querySelector("[data-sessions-reading]")).not.toBeNull();
    expect(screen.queryByText("No sessions yet")).toBeNull();
    expect(document.querySelector("[data-empty-state]")).toBeNull();
  });

  it("says Unknown and why with Try again when the registry could not be read, never No sessions yet", async () => {
    const onRetry = vi.fn();
    renderPane({
      sessions: [],
      records: new Map(),
      readAtMs: null,
      listError: "No local host answered on its socket.",
      onRetry,
    });
    const unknown = document.querySelector(
      '[data-empty-state="sessions-unknown"]',
    ) as HTMLElement;
    expect(within(unknown).getByText("Unknown")).toBeDefined();
    expect(unknown.textContent).toContain(
      "No local host answered on its socket.",
    );
    expect(screen.queryByText("No sessions yet")).toBeNull();
    expect(
      document.querySelector('[data-empty-state="sessions-detail"]'),
    ).toBeNull();
    await userEvent.click(
      within(unknown).getByRole("button", { name: "Try again" }),
    );
    expect(onRetry).toHaveBeenCalledOnce();
  });
});

describe("SessionsPane: every host under its name", () => {
  const BUILD: SessionsPaneHost = {
    id: "h-build",
    name: "build-box",
    connected: true,
    sessions: [
      { key: "h-build:7", name: "deploy", cwd: "/srv/infra", state: "busy" },
    ],
  };
  const LAB: SessionsPaneHost = {
    id: "h-lab",
    name: "lab",
    connected: false,
    sessions: [
      { key: "h-lab:3", name: "logs", cwd: "/home/me/logs", state: "idle" },
    ],
  };

  it("lists this PC first with everything it ran before, then each remote host with its own running sessions", () => {
    renderPane({ remoteHosts: [BUILD, LAB] });
    const hosts = [...document.querySelectorAll("[data-sessions-host]")].map(
      (host) => host.getAttribute("aria-label"),
    );
    expect(hosts).toEqual(["This PC", "build-box", "lab"]);

    const local = screen.getByRole("region", { name: "This PC" });
    expect(within(local).getByRole("region", { name: "In Floti" })).toBeTruthy();
    expect(
      within(local).getByRole("region", { name: "Elsewhere on this PC" }),
    ).toBeTruthy();

    const build = screen.getByRole("region", { name: "build-box" });
    expect(build.textContent).toContain("deploy");
    expect(build.textContent).toContain("/srv/infra");
    expect(build.textContent).not.toContain("logs");
    expect(build.textContent).not.toContain("not connected");
  });

  it("dims a host that is not connected and says it is retrying, keeping its sessions listed", () => {
    renderPane({ remoteHosts: [BUILD, LAB] });
    const lab = screen.getByRole("region", { name: "lab" });
    expect(lab.getAttribute("data-sessions-host-connected")).toBe("false");
    expect(lab.textContent).toContain("reconnecting");
    const row = lab.querySelector('[data-remote-session="h-lab:3"]');
    expect(row?.textContent).toContain("logs");
    expect(row?.parentElement?.className).toContain("opacity-50");
    // The connected one is not dimmed.
    const build = screen.getByRole("region", { name: "build-box" });
    expect(
      build.querySelector("[data-remote-session]")?.parentElement?.className,
    ).not.toContain("opacity-50");
  });

  it("S18, S19: says a host’s floti is too old with Update floti, or newer with Update Floti on this PC, naming both protocols", async () => {
    const onUpdateFloti = vi.fn();
    renderPane({
      remoteHosts: [
        {
          ...LAB,
          floti: { verdict: "tooOld", host: "0.9", client: "1.0" },
          onUpdateFloti,
        },
        {
          ...BUILD,
          id: "h-far",
          name: "far",
          connected: false,
          floti: { verdict: "newer", host: "2.0", client: "1.0" },
        },
      ],
    });
    const lab = screen.getByRole("region", { name: "lab" });
    expect(lab.querySelector("[data-sessions-host-floti]")?.textContent).toBe(
      "Host too old",
    );
    expect(lab.textContent).toContain(
      "The host is too old for this Floti desktop.",
    );
    await userEvent.click(
      within(lab).getByRole("button", { name: "Update host" }),
    );
    expect(onUpdateFloti).toHaveBeenCalledTimes(1);

    const far = screen.getByRole("region", { name: "far" });
    expect(far.querySelector("[data-sessions-host-floti]")?.textContent).toBe(
      "Host is newer",
    );
    expect(far.textContent).toContain(
      "The host is newer than this Floti desktop. Update Floti desktop.",
    );
    expect(
      within(far).queryByRole("button", { name: "Update host" }),
    ).toBeNull();
  });

  it("says a connected host’s floti is older, naming both versions, with Update floti, and keeps its sessions undimmed", async () => {
    const onUpdateFloti = vi.fn();
    renderPane({
      remoteHosts: [
        {
          ...BUILD,
          floti: { verdict: "older", host: "2.5.0", client: "2.6.0" },
          onUpdateFloti,
        },
      ],
    });
    const build = screen.getByRole("region", { name: "build-box" });
    expect(build.querySelector("[data-sessions-host-floti]")?.textContent).toBe(
      "Update available",
    );
    expect(build.textContent).toContain(
      "The host runs 2.5.0; this app includes 2.6.0.",
    );
    expect(build.textContent).not.toContain("not connected");
    expect(
      build.querySelector("[data-remote-session]")?.parentElement?.className,
    ).not.toContain("opacity-50");
    await userEvent.click(
      within(build).getByRole("button", { name: "Update host" }),
    );
    expect(onUpdateFloti).toHaveBeenCalledTimes(1);
  });

  it("lists a build-box session with no tab here as not open here, with Open and End through build-box", async () => {
    const onOpenSession = vi.fn();
    const onEndSession = vi.fn();
    renderPane({
      remoteHosts: [
        {
          ...BUILD,
          sessions: [
            {
              key: "h-build:7",
              name: "deploy",
              cwd: "/srv/infra",
              state: "busy",
              openHere: false,
            },
            {
              key: "h-build:8",
              name: "watch",
              cwd: "/srv/infra",
              state: "idle",
              openHere: true,
            },
          ],
          onOpenSession,
          onEndSession,
        },
      ],
    });
    const build = screen.getByRole("region", { name: "build-box" });
    const row = build.querySelector<HTMLElement>(
      '[data-not-open-here="h-build:7"]',
    )!;
    expect(row.textContent).toContain("not open here");
    await userEvent.click(
      within(row).getByRole("button", { name: "Open deploy" }),
    );
    expect(onOpenSession).toHaveBeenCalledWith("h-build:7");
    await userEvent.click(
      within(row).getByRole("button", { name: "End deploy" }),
    );
    expect(onEndSession).toHaveBeenCalledWith("h-build:7");
    // The one with a tab here offers neither.
    expect(
      within(build).queryByRole("button", { name: "Open watch" }),
    ).toBeNull();
    expect(build.querySelector('[data-not-open-here="h-build:8"]')).toBeNull();
  });

  it("S1, S4: lists each port a build-box session listens on with Open in browser, which asks for that port, and says where it is forwarded while it is", async () => {
    const onOpenPort = vi.fn();
    renderPane({
      remoteHosts: [
        {
          ...BUILD,
          sessions: [
            {
              key: "h-build:7",
              name: "deploy",
              cwd: "/srv/infra",
              state: "busy",
              ports: [
                {
                  port: 5173,
                  pid: 11,
                  process: "node",
                  addresses: ["127.0.0.1"],
                },
                { port: 8080, pid: 12, process: "api", addresses: ["0.0.0.0"] },
              ],
              forwarded: new Map([[8080, 49152]]),
            },
          ],
          onOpenPort,
        },
      ],
    });
    const build = screen.getByRole("region", { name: "build-box" });
    const vite = build.querySelector<HTMLElement>(
      '[data-remote-port="h-build:7:5173"]',
    )!;
    expect(vite.textContent).toContain("5173");
    expect(vite.textContent).toContain("node");
    expect(vite.textContent).not.toContain("forwarded");
    await userEvent.click(
      within(vite).getByRole("button", { name: "Open in browser" }),
    );
    expect(onOpenPort).toHaveBeenCalledWith("h-build:7", 5173);

    const api = build.querySelector<HTMLElement>(
      '[data-remote-port="h-build:7:8080"]',
    )!;
    expect(api.querySelector("[data-port-forwarded]")?.textContent).toBe(
      "forwarded to localhost:49152",
    );
    await userEvent.click(
      within(api).getByRole("button", { name: "Open in browser" }),
    );
    expect(onOpenPort).toHaveBeenLastCalledWith("h-build:7", 8080);
  });

  it("says why a port could not be opened, and lists none for a session it has no ports for", () => {
    renderPane({
      remoteHosts: [
        {
          ...BUILD,
          sessions: [
            {
              key: "h-build:7",
              name: "deploy",
              cwd: "/srv/infra",
              state: "busy",
              ports: [
                {
                  port: 5173,
                  pid: 11,
                  process: "node",
                  addresses: ["127.0.0.1"],
                },
              ],
              portProblem:
                "That host is not connected.",
            },
            {
              key: "h-build:8",
              name: "watch",
              cwd: "/srv/infra",
              state: "idle",
              ports: [],
            },
          ],
          onOpenPort: vi.fn(),
        },
      ],
    });
    const build = screen.getByRole("region", { name: "build-box" });
    expect(
      build.querySelector('[data-remote-port-problem="h-build:7"]')
        ?.textContent,
    ).toBe("That host is not connected.");
    expect(
      build.querySelectorAll('[data-remote-port^="h-build:8:"]'),
    ).toHaveLength(0);
  });

  it("draws the list as it was while this PC is the only host", () => {
    renderPane({ remoteHosts: [] });
    expect(document.querySelectorAll("[data-sessions-host]")).toHaveLength(0);
    expect(screen.getByRole("region", { name: "In Floti" })).toBeTruthy();
  });
});
