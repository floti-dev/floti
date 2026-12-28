---
name: dev
description: Running Floti in development, looking at a change, and the diagnostic drivers. Use before launching the app to look at something, driving the window you have open, or diagnosing a problem a test cannot reach.
---

## The dev build

```bash
pnpm dev            # its own data directory; the database is a copy of the real one
pnpm dev --fresh    # no database: the first-run state
pnpm dev --drive    # a remote debugging port for drive-dev.mjs, and only the fake agents
```

- Before it opens a window, `pnpm dev` checks the floti in `CARGO_TARGET_DIR`
  (else `target/`) and runs `cargo build -p floti-host --bin floti --features
  testkit` (at most 4 jobs) when it is missing, older than the client in
  protocol or version, or not stamped as built with `testkit`
  (`floti.exe.features` beside it). A failed build stops it with cargo's error
  and opens nothing. A dev host still running from an earlier window keeps
  running the build it started from, and its environment.
- The data directory is `%LOCALAPPDATA%\Floti Dev\dev\floti-data`, seeded each launch
  from a `VACUUM INTO` copy of the real database. Anything changed in dev,
  settings included, is gone at the next launch. A second `pnpm dev` gets
  `dev-2`.
- With `--drive`, every agent is a fake from `test/fake-agents`: each launch
  writes them under the dev folder's `fake-agents/` and chooses them in the
  database, and Claude Code's config folder is `fake-agents/claude`. A new
  session, a restore, a History resume and an agent-started child all run a
  fake, and the console names each program. `--fresh` starts that folder over.
  The choice reaches the dev host's own settings (`floti-data/host/data`),
  which outlast the window, so a plain `pnpm dev` takes every program under
  `Floti Dev` back out of them before its window opens: through a dev host
  still running (its own settings write), or its database when none runs.
- `--drive` offers a fake of every backend: Claude Code (the default), Codex
  (`CODEX_HOME` is `fake-agents/codex`), Antigravity (`agy`, its state root
  `fake-agents/antigravity` through `FLOTI_ANTIGRAVITY_STATE_DIR`, with its
  onboarding already done), Pi (its folder `fake-agents/pi` through
  `FLOTI_PI_AGENT_DIR`) and the other fake agent (`other-agent`, "Other
  agent"), whose conversations are kept in `fake-agents/other-agent`. So the
  launcher's and the profile editor's Backend pickers show, and a session can
  be started on any. The host offers the other agent only because it was
  built with `testkit` and the window sets `FLOTI_DRIVE_OTHER_AGENT`.
- Without `--drive`, `~/.claude` and `claude` are the real ones, because
  `CLAUDE_CONFIG_DIR` moves credentials and a dev app that cannot sign in
  cannot host a session. Those dev sessions land in the real
  `~/.claude/history.jsonl`.
- Templates are copied once and then left alone; `--fresh` re-copies them.

`pnpm dev:live` runs against the installed app's `%LOCALAPPDATA%\Floti\desktop`. Do not use it
unless the owner asks.

## Looking at the window

With `pnpm dev --drive` running:

```bash
node packages/desktop/scripts/drive-dev.mjs text             # what the window says
node packages/desktop/scripts/drive-dev.mjs controls         # every button, by label
node packages/desktop/scripts/drive-dev.mjs eval "window.dispatchEvent(new KeyboardEvent('keydown', {key: 'h', ctrlKey: true}))"   # History
node packages/desktop/scripts/drive-dev.mjs eval "window.desktop.invoke('settings:write', {...})"
node packages/desktop/scripts/drive-dev.mjs shot history.png
```

`shot` captures the renderer's own pixels, so it works with the window covered.
The port is off unless `--drive` asks for it.

## Diagnostic drivers

These drive the real window and are tools for diagnosis, not tests. Nothing has
to pass them before a change is done. Each runs in its own data directory under
`%LOCALAPPDATA%\Floti Dev\checks\<name>`.

| command | answers |
|---|---|
| `pnpm fidelity` | does xterm still render a TUI correctly (spike page, no sessions) |
| `pnpm claude-check` | does the real `claude` CLI behave inside Floti's terminal |
| `pnpm packaging-check` | first run, the built artefacts and the personal-path audit; only when the owner asks |

`pnpm agent-check codex|antigravity` drives no window: it runs the real
`codex` or `agy` CLI as the host starts it, compares it with the backend and
the fake, and leaves no CLI process behind (docs/TESTING.md, "Checking a real
agent CLI"). `pnpm codex-check` is `pnpm agent-check codex`. The owner runs
it by hand; an agent never runs it against a real CLI.

Most take `--only=<group>`; the `GROUPS` constant in each driver is the list.
