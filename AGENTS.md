# Floti - Agent Instructions

Floti runs coding agents (Claude Code, Codex, Antigravity, Pi, OpenCode) in terminals it
hosts, with a desktop app in Electron and React, a phone app, and one Rust host
per computer that owns every session. It runs each agent's own CLI and never
reimplements it.

This file holds what an agent must not break, a short rule each. How a part
works and why is in its doc: read the section you are changing first.

- [ARCHITECTURE.md](docs/ARCHITECTURE.md): processes, sessions, panels, overlays, files, speech, the phone
- [AGENT-TOOLS.md](docs/AGENT-TOOLS.md): the tools Floti gives agents, children, roles
- [SECURITY.md](docs/SECURITY.md): credentials, keys, phones, the route, the relay, sharing
- [DESIGN.md](docs/DESIGN.md): the design system. All UI work follows it
- [TESTING.md](docs/TESTING.md), [PACKAGING.md](docs/PACKAGING.md) (builds, data folders, network posture), [PLUGINS.md](docs/PLUGINS.md)
- [SPEC.md](docs/SPEC.md): the evidence behind past decisions, for when a change would reverse one

Update `docs/` when an invariant, an outside contract or what a user does
changes, not for a refactor. Add a line here only for a new rule.

## Layout

`packages/`: `core` (shared types and store), `ui` (React), `desktop`
(Electron), `mobile` (Expo; its own workspace), `relay` (Cloudflare Worker; its
own workspace), `plugin-sdk`. `crates/`: `host` (the `floti` binary),
`floti-protocol` (generates `generated/`), `route`, `mobile-core`, `push-open`,
`screen-resize`, `speech-*`, `cleanup-engine`. `test/fake-*`: the agents,
tailscale and ssh that tests drive. `core` and `ui` export TypeScript source,
so there is one build step.

`pnpm dev` runs the app on data of its own, `pnpm check` is CI's gate, `pnpm
build` builds.

## Testing

- A test sits in the lowest tier that can prove what it checks: unit,
  integration, then very few end-to-end. One tier proves a rule; don't repeat
  it in another.
- While building, run only the tests for what changed, once each. Nobody runs
  `pnpm check`, `pnpm test` or a whole crate's tests locally unless the owner
  asks. End-to-end tests run only before a stable release.
- Tests that start a host, a session or an agent program run on GitHub (`gh
  workflow run host.yml --ref <branch>`); locally, only the compile check and
  the change's unit tests.
- No real agent program is run unless the owner asks.
- A Rust run names its binary: `--lib`, or `--test it_core`, `it_agents`,
  `it_plugins` or `it_remote` with `-E 'test(<module>::)'`.
- A branch merges on its own tests and a review that reads their results.
  Nobody waits on CI.
- Every change ships with its tests; a bug gets a failing test before the fix.
- A test waits on an event or a condition, never on time, and cleans up by
  construction: its folders are under its run's root and its processes end with
  it. Speed budgets are `*.speed.test.ts` or `#[ignore]`d `speed` modules,
  never in CI.
- Tests drive the fakes, never a real agent, tailscale, ssh or `~/.ssh`.

## UI

- Draw with the shared controls (DESIGN.md §4) and semantic tokens only. No
  boxes inside a card, no outlined buttons, one main button in view, no
  capitals as a style. What the tokens can't express is a DESIGN.md amendment.
- Look at a change before calling it done: `pnpm dev --drive`, then
  `drive-dev.mjs shot` (the `dev` skill).

## Boundaries

- The browser bundle imports values from `@floti/core/types`, `/chat` or `/speech`, never the
  package root.
- Every channel is declared in `shared/ipc.ts`, and in `crates/floti-protocol`
  or listed there as client-only with a reason. Then run `cargo run -p
  floti-protocol --bin generate`. Electron IPC carries only the client-only
  ones. A feature adds a channel, not a bridge method; `term:*` and `session:*`
  never mix.
- Main runs no session, terminal, config reader or scan of its own: those are
  the host's. The host never opens `desktop.db`, and only main's `will-quit`
  closes it.
- The host owns process lifetime, and the keeper holds every pty: a host that
  crashes takes no session with it, one that is stopped ends them all. On its
  own Floti stops the host only to restart an older local one.
- Which panels a session or group has is the host's; where they stand is each
  device's. Closing a panel ends no session and no terminal.
- Nothing Floti runs in the background shows a window: start the host with
  `process_tree::start_detached`, and console programs through
  `launcher::windowless` or `process_tree`. Nothing starts at sign-in on
  Windows.
- What differs by OS sits behind one interface in `crates/host/src/platform`
  (`treeKill` and `isolate.mjs` in the desktop), and nothing outside it
  branches on the OS. Nothing needs elevation. Links are junctions on Windows.
  An OS without an implementation says Unknown.
- Another computer is reached through the user's own `ssh -o BatchMode=yes`,
  their command or `wsl.exe`. Never add another ssh option, skip a host-key check, touch `~/.ssh` or
  hold an SSH secret on a computer. The phone has a key of its own, which never
  leaves it.
- Never use `@anthropic-ai/claude-agent-sdk`, and run no agent in an RPC or
  JSON mode in place of its TUI.
- Floti draws no conclusion from what a session's screen shows and passes every
  byte on untouched; it reads only OSC 7501 reports and a plain terminal's
  title. A chat comes from the agent's own records. Floti adds no approval: its
  hook allows, refuses, or leaves the question to the agent's own prompt, which
  a client may answer with the backend's declared keys or its plugin's reply
  while the host says the session waits on it.

## Credentials and keys

- Never open, copy, print or store an agent's or GitHub's credential, or run a
  command that prints one. Backends list theirs in `credential_paths`. Signed
  in is told by the agent's own status command or a file existing, else
  Unknown. In `~/.claude/sessions` read `.json` files only.
- Never log, print by `Debug` or put in an error: a private key, a phone's code,
  the route's address, a push address or its message, or what was dictated. The
  first three are never given to an agent either. Logs name a key by its
  fingerprint.
- Browser cookies are handled only in `main/browserCookies.ts`; no name or
  value of one leaves main.
- The plugin secret store is the one place Floti keeps a user's secret: one
  they typed there, sealed by the OS, never sent to a client.
- The user's login is the access to Floti: add no approval, role or pairing.
  The one other way in is for a phone added by a code, which works once, for 10
  minutes; after that the phone is known by its key.
- Crypto is snow, through `floti_protocol::noise`; never hand-rolled.
- Reaching a computer from anywhere is off until it is turned on, and leads
  only to SSH and the host, never to a place a caller names. The push relay is
  contacted only while a phone is registered.
- Nothing dictated is kept, but in the `speech-samples` folder a user made by
  hand. Downloads are pinned by size and SHA-256.
- The network posture reads the same in README, docs/PACKAGING.md,
  `shared/ipc.ts` and SPEC 5; change all four together. Floti makes no request
  on its own but the update check and, where the system has none, the spelling
  dictionary.

## Browser pane

- `will-navigate` and `setWindowOpenHandler` stay denied in `main/index.ts`.
  Browser views are let through by the registry there: widen the registry,
  never the guard.
- Every navigation goes through `browserReachAllows`, an agent's also through
  `agentReach`. `file:` and custom schemes are refused. Self-signed
  certificates pass on loopback only, and permissions are denied but for
  clipboard writing and fullscreen.
- Reach a view's contents only through `contentsOf`. Whatever is drawn over a
  page says so to `overlay.ts` or `pageCovers.ts`, as a native view covers all
  DOM. A view stays out of the top 36px but in fullscreen.

## Agent tools

- What a user can do in Floti an agent can too: a feature ships with its tools,
  which act through what the user's click calls, with a toast and Undo.
- Add a limit on agents only when the owner asked for it. Among those that
  stand: no wider permission mode than its own for a session it starts for the
  user; no answering a permission
  prompt; no stopping the host (restarting is allowed), disconnecting a device,
  adding or removing a phone, or clearing cookies.
- The host serves the tools, on `127.0.0.1` only, with a bearer token for each
  session and no route without one. A family that is off has no route and no
  tool. Tools are registered per launch, never in an agent's own config.
- No tool returns a session's argv or a child's command line. An agent can read
  any session's conversation.
- `floti-agents` reaches the caller's own children, `sessions_send` any other
  live session, always named as an agent and never as the user. Nothing is
  typed into a permission prompt or over a person's typing.
- Shares reach only ports of the caller's own tree, and artifacts, and only
  with `sharePages` on; never a debugger's port. A public link is made only when
  asked for, and shows as Public until it is stopped.
- Each tool allowed without asking is a rule of its own, never a wildcard, and
  a user's deny rule wins. A server's `instructions` don't reach every agent: a
  rule goes in `agent/guidance.rs`, within the budget its tests hold, or in the
  description of the one tool it is about.

## Plugins

- A manifest change starts in `packages/plugin-sdk`, which ships nothing from
  outside its folder and reaches authors only with its version bump.
- A plugin page has no network but `floti.fetch`, and `floti.exec` runs only
  programs its manifest names, without a shell. It starts a session or opens a
  link only from a click. Its failure shows in its own surface.
- Plugin frames live outside React and move with `moveBefore`.

## Overlays and sessions

- Overlays hold junctions into real repositories, so they are never in `%TEMP%`. Whatever removes one, or
  walks a template, unlinks links and never walks into them: a recursive `rm`
  has emptied a repository through one. Launch folders are swept only at start,
  where every owner is provably dead.
- A launch writes nothing in an agent's config folder: what it needs goes in
  its launch folder. Floti changes only Pi's `models.json` and `settings.json`,
  when asked. Shipped templates and agents never overwrite the user's.
- "Could not look" (`null`, Unknown) and "nothing there" (`[]`) are never
  merged. A signal that can't be read leaves a session without a state.
- A conversation resumes in the folder history recorded. Find Claude Code's
  transcripts by scanning for `<uuid>.jsonl`, never by deriving a path.
- `terminal.ts`, `session/env.rs` and `ptyEnv` are tuned together for TUI
  fidelity (SPEC 8.3).

## The installed app, releases and tracking

- Never run `pnpm verify:installer --yes`, `pnpm dist:win` for it, `pnpm
  dev:live` or `packaging-check` unless the owner asks: the first three act on
  the installed Floti or its data.
- A stable release is a version bump and a CHANGELOG section merged to `main`;
  a preview is a workflow run (the `procedures` skill).
- Nothing in the repository names a task by id, a person or a personal path.
  Facts about one machine go in `CLAUDE.local.md`.
