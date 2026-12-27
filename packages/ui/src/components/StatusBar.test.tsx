import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { StatusBar, type StatusBarProps } from "./StatusBar";

function renderBar(overrides: Partial<StatusBarProps> = {}) {
  const props: StatusBarProps = {
    sessions: { working: 0, waiting: 0, error: 0, idle: 0 },
    onShowWaiting: vi.fn(),
    mode: null,
    version: "0.4.2",
    update: null,
    onOpenUpdate: vi.fn(),
    ...overrides,
  };
  return render(<StatusBar {...props} />);
}

/** What the bar says, segment by segment, dividers as `|`. */
function segments(): string[] {
  return [...screen.getByRole("contentinfo").children].map(
    (child) => child.textContent ?? "",
  );
}

describe("StatusBar: which Floti", () => {
  it("leads with the version, the build and a newer release, then the sessions", () => {
    renderBar({
      mode: "dev",
      update: { latest: "0.5.0" },
    });
    expect(segments().slice(0, 4)).toEqual([
      "Floti 0.4.2",
      "dev",
      "0.5.0 available",
      "No sessions running",
    ]);
  });

  it("names no agent CLI and shows no plan usage", () => {
    renderBar({
      sessions: { working: 1, waiting: 1, error: 0, idle: 1 },
      hosts: [{ id: "local", name: "This PC", quitEnds: true, onOpen: vi.fn() }],
      plugins: [
        {
          id: "sample",
          name: "Sample",
          text: "2 unread",
          tone: "neutral",
          tooltip: null,
          onSelect: vi.fn(),
        },
      ],
    });
    expect(document.querySelector("[data-status-claude]")).toBeNull();
    expect(document.querySelector("[data-usage-segment]")).toBeNull();
    const text = screen.getByRole("contentinfo").textContent ?? "";
    expect(text).not.toMatch(/claude/i);
    expect(text).not.toMatch(/usage|%|Est\./i);
  });

  it("begins with the sessions while no version, build or release is known", () => {
    renderBar({ version: null });
    expect(segments()[0]).toBe("No sessions running");
  });

  it("reads the version, the sessions, the hosts and the plugins in that order", () => {
    renderBar({
      hosts: [
        { id: "local", name: "This PC", quitEnds: true, onOpen: vi.fn() },
      ],
      plugins: [
        {
          id: "sample",
          name: "Sample",
          text: "2 unread",
          tone: "neutral",
          tooltip: null,
          onSelect: vi.fn(),
        },
      ],
    });
    expect(segments().filter((segment) => segment !== "")).toEqual([
      "Floti 0.4.2",
      "No sessions running",
      "This PC · quit ends sessions",
      "2 unread",
    ]);
  });
});

describe("StatusBar: plugin items", () => {
  it("draws each plugin's word in its tone, right of the sessions, and a press opens it", () => {
    const onSelect = vi.fn();
    renderBar({
      plugins: [
        {
          id: "sample",
          name: "Sample",
          text: "2 unread",
          tone: "accent",
          tooltip: "Sample items",
          onSelect,
        },
        {
          id: "other",
          name: "Other",
          text: "Offline",
          tone: "danger",
          tooltip: null,
          onSelect: vi.fn(),
        },
      ],
    });
    const sample = screen.getByRole("button", { name: "2 unread" });
    expect(sample.getAttribute("data-status-plugin")).toBe("sample");
    expect(sample.getAttribute("title")).toBe("Sample items");
    expect(sample.className).toContain("text-accent-text");
    const other = screen.getByRole("button", { name: "Offline" });
    // No tooltip of its own: the plugin's name says whose word it is.
    expect(other.getAttribute("title")).toBe("Other");
    expect(other.className).toContain("text-danger");
    sample.click();
    expect(onSelect).toHaveBeenCalledTimes(1);
    const all = segments();
    expect(all.indexOf("2 unread")).toBeGreaterThan(
      all.indexOf("No sessions running"),
    );
    // The last thing on the bar.
    expect(all[all.length - 1]).toBe("Offline");
  });

  it("draws no rule for plugins when none has an item", () => {
    renderBar({ plugins: [] });
    expect(document.querySelectorAll("[data-status-plugin]")).toHaveLength(0);
  });
});

describe("StatusBar: the hosts sessions run in", () => {
  it("names this PC’s host and that quitting ends its sessions, and a press opens Settings", () => {
    const onOpen = vi.fn();
    renderBar({
      hosts: [{ id: "local", name: "This PC", quitEnds: true, onOpen }],
    });
    const item = screen.getByRole("button", {
      name: "Host This PC · quit ends sessions",
    });
    expect(item.getAttribute("data-status-host")).toBe("ends");
    const all = segments();
    // After the sessions.
    expect(
      all.slice(
        all.indexOf("No sessions running") + 1,
        all.indexOf("No sessions running") + 2,
      ),
    ).toEqual(["This PC · quit ends sessions"]);
    item.click();
    expect(onOpen).toHaveBeenCalledTimes(1);
  });

  it("S9: says this PC’s host runs an older floti, naming both versions, and a press opens Settings", () => {
    const onOpen = vi.fn();
    renderBar({
      hosts: [
        {
          id: "local",
          name: "This PC",
          quitEnds: true,
          versions: { older: "host", host: "2.4.0", desktop: "2.4.1", beforeRestart: false },
          onOpen,
        },
      ],
    });
    const item = screen.getByRole("button", {
      name: "Host This PC · update available",
    });
    expect(item.getAttribute("data-status-host")).toBe("older");
    expect(item.getAttribute("title")).toContain("This PC’s host is 2.4.0. Restart it to update to 2.4.1.");
    item.click();
    expect(onOpen).toHaveBeenCalledTimes(1);
  });

  it("S17: a host on protocol 1.x names both versions, and that a restart keeps every session running", () => {
    const onOpen = vi.fn();
    renderBar({
      hosts: [
        {
          id: "local",
          name: "This PC",
          quitEnds: true,
          versions: { older: "host", host: "protocol 1.4", desktop: "protocol 2.0", beforeRestart: true },
          onOpen,
        },
      ],
    });
    const item = screen.getByRole("button", {
      name: "Host This PC · update available",
    });
    const title = item.getAttribute("title") ?? "";
    expect(title).toContain("This PC’s host is protocol 1.4. Restart it to update to protocol 2.0.");
    expect(title).not.toMatch(/History|notification-area|Stop host/);
    item.click();
    expect(onOpen).toHaveBeenCalledTimes(1);
  });

  it("says this PC’s host is updating while Floti restarts it, in place of the older host, with no warning and no action", () => {
    const onOpen = vi.fn();
    renderBar({
      hosts: [
        {
          id: "local",
          name: "This PC",
          quitEnds: true,
          versions: { older: "host", host: "protocol 3.1", desktop: "protocol 4.1", beforeRestart: false },
          updating: true,
          onOpen,
        },
      ],
    });
    expect(screen.queryByRole("button", { name: /This PC/ })).toBeNull();
    const item = document.querySelector('[data-status-host-id="local"]') as HTMLElement;
    expect(item.getAttribute("data-status-host")).toBe("updating");
    expect(item.textContent).toBe("This PC · updating host…");
    expect(item.getAttribute("title")).toBeNull();
    expect(item.className).not.toContain("text-warn");
    item.click();
    expect(onOpen).not.toHaveBeenCalled();
  });

  it("S8: a Floti behind its host says to update Floti", () => {
    renderBar({
      hosts: [
        {
          id: "local",
          name: "This PC",
          quitEnds: true,
          versions: { older: "desktop", host: "protocol 2.2", desktop: "protocol 2.0" },
          onOpen: vi.fn(),
        },
      ],
    });
    const item = screen.getByRole("button", { name: "Host This PC · host is newer" });
    expect(item.getAttribute("title")).toContain("Update Floti desktop.");
  });

  it("S10: with the same floti there is no offer", () => {
    renderBar({
      hosts: [{ id: "local", name: "This PC", quitEnds: true, versions: null, onOpen: vi.fn() }],
    });
    expect(screen.getByRole("button", { name: "Host This PC · quit ends sessions" })).toBeTruthy();
    expect(screen.queryByText(/Restart host to update/)).toBeNull();
  });

  it("says quitting keeps them when the setting does", () => {
    renderBar({
      hosts: [
        { id: "local", name: "This PC", quitEnds: false, onOpen: vi.fn() },
      ],
    });
    expect(
      screen
        .getByRole("button", { name: "Host This PC · quit keeps sessions" })
        .getAttribute("data-status-host"),
    ).toBe("keeps");
  });

  it("S12: names each host, this PC first, and what quitting does there, and each opens its own setting", () => {
    const openLocal = vi.fn();
    const openBuild = vi.fn();
    const openLab = vi.fn();
    renderBar({
      hosts: [
        { id: "local", name: "This PC", quitEnds: true, onOpen: openLocal },
        {
          id: "h-build",
          name: "build-box",
          quitEnds: false,
          onOpen: openBuild,
        },
        { id: "h-lab", name: "lab", quitEnds: true, onOpen: openLab },
      ],
    });
    const all = segments();
    const first = all.indexOf("This PC · quit ends sessions");
    expect(all.slice(first, first + 3)).toEqual([
      "This PC · quit ends sessions",
      "build-box · quit keeps sessions",
      "lab · quit ends sessions",
    ]);
    screen
      .getByRole("button", { name: "Host build-box · quit keeps sessions" })
      .click();
    expect(openBuild).toHaveBeenCalledTimes(1);
    expect(openLocal).not.toHaveBeenCalled();
    screen.getByRole("button", { name: "Host lab · quit ends sessions" }).click();
    expect(openLab).toHaveBeenCalledTimes(1);
    screen
      .getByRole("button", { name: "Host This PC · quit ends sessions" })
      .click();
    expect(openLocal).toHaveBeenCalledTimes(1);
  });

  it("says a host it lost is not connected and retrying, and still says what quitting does in its tooltip", () => {
    renderBar({
      hosts: [
        { id: "local", name: "This PC", quitEnds: true, onOpen: vi.fn() },
        {
          id: "h-build",
          name: "build-box",
          quitEnds: false,
          retrying: true,
          onOpen: vi.fn(),
        },
      ],
    });
    const item = screen.getByRole("button", {
      name: "Host build-box · reconnecting",
    });
    expect(item.getAttribute("data-status-host")).toBe("retrying");
    expect(item.getAttribute("title")).toContain("keeps the sessions");
    expect(item.className).toContain("text-warn");
  });

  it("S5: a host whose ssh cannot reach it says not reachable, with the last line unedited and the line to try by hand in its hover text, and opens Settings", () => {
    const onOpen = vi.fn();
    const lastLine =
      "ssh: Could not resolve hostname build-box: Name or service not known";
    renderBar({
      hosts: [
        { id: "local", name: "This PC", quitEnds: true, onOpen: vi.fn() },
        {
          id: "h-build",
          name: "build-box",
          quitEnds: false,
          retrying: true,
          unreachable: { lastLine },
          onOpen,
        },
      ],
    });
    const item = screen.getByRole("button", {
      name: "Host build-box · not reachable",
    });
    expect(item.getAttribute("data-status-host")).toBe("unreachable");
    const title = item.getAttribute("title") ?? "";
    expect(title.split("\n")).toContain(`Floti cannot reach build-box: ${lastLine}`);
    expect(title).not.toMatch(/password/i);
    item.click();
    expect(onOpen).toHaveBeenCalledTimes(1);
  });

  it("S11: a connected host's item shows its round trip, with hover text saying what it measures; This PC's shows none, and one not connected says it is retrying", () => {
    renderBar({
      hosts: [
        {
          id: "local",
          name: "This PC",
          quitEnds: true,
          roundTripMs: 3,
          onOpen: vi.fn(),
        },
        {
          id: "h-build",
          name: "build-box",
          quitEnds: false,
          roundTripMs: 42,
          onOpen: vi.fn(),
        },
        {
          id: "h-lab",
          name: "lab",
          quitEnds: true,
          retrying: true,
          roundTripMs: null,
          onOpen: vi.fn(),
        },
      ],
    });
    const build = screen.getByRole("button", {
      name: "Host build-box · 42 ms · quit keeps sessions",
    });
    expect(build.getAttribute("data-status-round-trip")).toBe("42");
    expect(build.getAttribute("title")).toContain(
      "Typing on build-box takes 42 ms to show.",
    );
    expect(build.getAttribute("title")).toContain("keeps the sessions");
    // This PC's own host is no network away: no figure, whatever it is given.
    const local = screen.getByRole("button", {
      name: "Host This PC · quit ends sessions",
    });
    expect(local.hasAttribute("data-status-round-trip")).toBe(false);
    expect(
      screen
        .getByRole("button", { name: "Host lab · reconnecting" })
        .hasAttribute("data-status-round-trip"),
    ).toBe(false);
  });

  it("names no round trip for a connected host before its first answer", () => {
    renderBar({
      hosts: [
        {
          id: "h-build",
          name: "build-box",
          quitEnds: false,
          roundTripMs: null,
          onOpen: vi.fn(),
        },
      ],
    });
    expect(
      screen
        .getByRole("button", { name: "Host build-box · quit keeps sessions" })
        .getAttribute("title"),
    ).not.toMatch(/keystroke/);
  });

  it("shows no host item while sessions run in Floti itself", () => {
    renderBar({ hosts: [] });
    expect(document.querySelectorAll("[data-status-host]")).toHaveLength(0);
  });
});

describe("StatusBar: sessions", () => {
  it("says how many sessions report an error, apart from the idle ones", () => {
    renderBar({ sessions: { working: 1, waiting: 0, error: 1, idle: 2 } });
    expect(segments().slice(1, 4)).toEqual([
      "1 working",
      "1 in error",
      "2 idle",
    ]);
    const error = document.querySelector('[data-status-sessions="error"]');
    expect(error?.querySelector('[data-state-mark="error"]')).not.toBeNull();
  });

  it("counts the commands sessions run apart from the idle ones, with a command's glyph", () => {
    renderBar({
      sessions: { working: 1, waiting: 0, error: 0, running: 1, idle: 2 },
    });
    expect(segments().slice(1, 4)).toEqual([
      "1 working",
      "1 running",
      "2 idle",
    ]);
    const running = document.querySelector('[data-status-sessions="running"]');
    expect(running?.querySelector("svg")).not.toBeNull();
  });

  it("counts those that wait on their own work apart from the idle ones and from those that need you", () => {
    renderBar({
      sessions: { working: 0, waiting: 1, error: 0, pending: 2, idle: 1 },
    });
    expect(segments().slice(1, 4)).toEqual([
      "1 needs you",
      "2 waiting",
      "1 idle",
    ]);
  });

  it("counts a lone one waiting on its own work as running, not as none", () => {
    renderBar({
      sessions: { working: 0, waiting: 0, error: 0, pending: 1, idle: 0 },
    });
    expect(segments()).toContain("1 waiting");
    expect(segments()).not.toContain("No sessions running");
  });

  it("counts a lone running command as a session running, not as none", () => {
    renderBar({
      sessions: { working: 0, waiting: 0, error: 0, running: 1, idle: 0 },
    });
    expect(segments()).toContain("1 running");
    expect(segments()).not.toContain("No sessions running");
  });

  it("counts a lone erroring session as running, not as none", () => {
    renderBar({ sessions: { working: 0, waiting: 0, error: 1, idle: 0 } });
    expect(segments()).toContain("1 in error");
    expect(segments()).not.toContain("No sessions running");
  });
});

it("always ends with the panels' key, lit while the next key is the panels'", () => {
  const isLit = (on: boolean): boolean => {
    const { unmount } = renderBar({ panelKey: { label: "Ctrl+Space", on } });
    const last = screen.getByRole("contentinfo").lastElementChild!;
    expect(last.textContent).toBe("Ctrl+Space");
    const lit = last.classList.contains("text-fg");
    unmount();
    return lit;
  };
  expect([isLit(false), isLit(true)]).toEqual([false, true]);
});
