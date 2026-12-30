# Floti - Agent Instructions

Floti is a Windows desktop shell for the Claude Code CLI. It hosts `claude` in
terminals and adds what the CLI does not have around it: project discovery,
profiles, session history, panels that render notes and artifacts, and
a browser pane. Electron and React. It shells out to the
`claude` CLI and never reimplements it.

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) - what each process owns, how
  sessions live and end, arrangements and panels, the browser pane, overlays,
  templates, Files. Read the part you are changing first.
- [docs/AGENT-TOOLS.md](docs/AGENT-TOOLS.md) - the host's agent tools listener
  and its families: `floti-browser`, `floti-sessions`, `floti-agents` (children,
  news, the queue, waits, worktrees, resume, command children), plugin tools,
  and agent definitions.
- [docs/PLUGINS.md](docs/PLUGINS.md) - how Floti runs plugins: API versions,
  pages, backgrounds, programs, tools and sessions.
- [docs/SECURITY.md](docs/SECURITY.md) - credentials, device and host keys, the
  plugin secret store, the browser's permissions.
- [docs/DESIGN.md](docs/DESIGN.md) - the design system. All UI work follows it.
- [docs/TESTING.md](docs/TESTING.md) - how the app is tested.
- [docs/PACKAGING.md](docs/PACKAGING.md) - what the build produces, where the
  data goes, the network posture.
- [docs/SPEC.md](docs/SPEC.md) - the evidence behind past decisions. Look there
  when a change would reverse one; it is reference, not required reading.

This file holds what an agent must not break, one short rule each. How a
subsystem behaves lives in its doc under `docs/`, and the reasoning behind a
rule in a comment at the code it governs. Update `docs/` only when an
invariant, external contract, or user-visible workflow changes—not for internal
refactors or test-only changes. A line is added here only for a new rule.

## Layout

```
packages/
├── core/     # what clients share: the host's answer shapes (types.ts), desktop.db and its copy into the host (store), layout, themes
├── ui/       # React components
├── desktop/  # Electron main, preload and renderer
├── mobile/   # the phone app: React Native on Expo, a pnpm workspace of its own
├── relay/    # the push relay: a Cloudflare Worker that hands sealed notifications to Google and Apple, a pnpm workspace of its own
└── plugin-sdk/ # manifest validator, bridge types, floti-plugin CLI, authoring guide
examples/sample-plugin/  # every plugin surface; the plugin the E2E tests drive
crates/
├── route/           # the way to a computer from anywhere, over iroh: both ends of it, used by the host and the phone app
├── push-open/       # opens a notification's sealed message, on Android and in an iPhone's extension
├── screen-resize/   # gives a terminal's screen another size as its pseudoconsole or pty has it, for the host and the phone app alike
├── speech-text/     # turns a speech model's text into what the user would have typed: fillers, spoken signs, names
├── speech-engine/   # the program that runs a speech model, built only with its `model` feature, and the frames between it and the host
├── speech-cleanup/  # turns what was said into what was meant: what to ask a language model, and which of its answers to believe
├── cleanup-engine/  # the program that runs a language model, built only with its `model` feature, and the frames between it and the host
├── mobile-core/     # the phone app's SSH and protocol client, exposed to React Native through uniffi
├── floti-protocol/  # the host-client protocol; generates JSON Schema and TypeScript into generated/
└── host/            # floti-host: the `floti` binary (`floti host`); per-OS code only in src/platform/*/{windows,macos,linux}.rs
    ├── src/agent/   # the AgentBackend trait; one module per agent (claude_code/), plain.rs for any command line
    └── src/keeper/  # `floti keeper`: the session keeper holding every session's and plain terminal's pty and tree
test/fake-agents/    # one fake CLI per agent backend, sharing common.mjs; tests drive these, never a real agent
test/fake-tailscale/ # a fake tailscale; no test runs the real one
test/fake-ssh/       # fake ssh, wsl.exe and a custom transport; tests reach no other computer or real distro and never touch ~/.ssh
```

pnpm workspaces with `node-linker=hoisted` (`.npmrc` says why). `core` and `ui`
export TypeScript source, so there is one build step. `crates/` is a Cargo
workspace (`Cargo.toml` at the root) for the Floti host; pnpm does not see it.

| command | does |
|---|---|
| `pnpm dev` | the app with its own data directory (see "Where the data lives") |
| `pnpm check` | typecheck, lint and the TypeScript unit and integration tests - the gate |
| `pnpm build` | production build |

## Testing

- Three tiers, and a test sits in the lowest one that can show what it checks:
  unit (most of them: one module's logic, with the disk, processes, network
  and clock faked), integration (real processes, ptys, sockets, folders and
  database files where meeting them is the point, with the fake agents in
  place of real ones) and end-to-end (very few: the main workflows, on their
  happy paths, through the built app). [docs/TESTING.md](docs/TESTING.md) says
  which kind a change needs.
- One tier proves a rule: test each behavior in the lowest tier that can prove
  it, and do not duplicate edge-case assertions across unit, integration,
  contract, and TypeScript tests. Integration tests prove wiring across real
  boundaries; rules and edge cases belong in unit tests.
- While building, run only the tests for what changed, once each. A full
  suite is a regression check that CI runs; nobody runs one locally unless
  the owner asks. End-to-end tests run only before a stable release is cut (the
  `procedures` skill): never while building, to check a fix or to finish a
  task. Something only an end-to-end run caught is a gap in the lower tiers:
  add the unit or integration test that fails for it, then fix it.
- A Rust test run names the binary that holds the tests: `--lib` for a
  module's tests, or one of the four integration binaries in
  `crates/host/tests/` (`--test it_core`, `--test it_agents`,
  `--test it_plugins`, `--test it_remote`) with `-E 'test(<module>::)'`. A
  filter alone builds and links every test binary in the crate first.
  `cargo check` finds compile errors without linking. A test that passed runs
  again only after the code it covers changed.
- `pnpm check` is the gate CI runs on every push to `main` (from
  `release.yml`) and on every pull request, beside the host's Rust tests in
  `.github/workflows/host.yml`. A push to any other branch runs no workflow;
  `gh workflow run <ci|floti|host>.yml --ref <branch>` runs one by hand.
  Locally nobody runs it, `pnpm test` or a whole crate's tests unless the
  owner asks. A branch merges on the tests for what it changed, run once by
  its worker, and a review that reads their results and runs only a test it
  doubts or one the worker skipped.
  Nobody waits on CI to merge.
- A test cleans up by construction, never by reaching its own teardown: every
  folder it makes is under its run's root, and every process it starts ends
  with it. `node scripts/test-leftovers.mjs <test command>` reports what a run
  left; it never deletes or kills.
- A speed or timing budget never runs in the gate or CI: it is a
  `*.speed.test.ts` file or a Rust `speed` module marked `#[ignore]`, and
  `pnpm test:speed` runs it, locally, on request, at the end of an effort.
- A test waits on an event or a polled condition, bounded by the shared
  patience, never on time. Logic driven by a timer, deadline or grace is tested
  by stepping time.
- Every change ships with its tests: a bug gets a failing test before the fix,
  a feature gets tests that cover it.
- The in-app drivers (`fidelity`, `claude-check`, `packaging-check`) and
  `scripts/drive-dev.mjs` are diagnostic tools, not tests. No change "owes" a
  driver run.

## UI

- Follow DESIGN.md: draw with the shared controls its §4 lists, and semantic
  tokens only (no raw hex and no share of a colour in components outside its
  foreign-ground islands). The sidebar and each panel is a card on the canvas,
  and nothing inside a card has a box round it; a button has a fill or nothing, never an
  outline, and one main button is in view; the accent fills only a switch that
  is on and a ticked checkbox; only what floats (menu, tooltip, toast, dialog)
  has a shadow; no capitals as a style, no weight past 500 but a title's and a
  heading's 600; mono for machine data. Anything the tokens cannot express is a
  DESIGN.md amendment.
- Look at a UI change before calling it done: `pnpm dev --drive`, then
  `node packages/desktop/scripts/drive-dev.mjs shot <file>.png`. A `--drive`
  window starts only the fake agents. The `dev` skill has the rest.

## Boundaries

- `packages/core` never imports Electron or React Native (`no-electron-in-core`
  in `eslint.config.js`). If core needs something from the host, the host passes
  it in.
- A value import into the browser bundle comes from `@floti/core/types`, or
  `@floti/core/chat` for a session's chat and `@floti/core/speech` for talking,
  never the package root. This
  fails at rollup, not at typecheck.
- Every channel a Floti page uses is declared in `shared/ipc.ts`. The preload
  exposes three generic functions on `window.desktop`; a feature adds a
  channel, not a bridge method. `term:*` (the spike page's single pty) and
  `session:*` (the host's sessions) never mix.
- A host channel added to `shared/ipc.ts` is also declared in
  `crates/floti-protocol`, or listed there as client-only with a reason
  (`channels/boundary.rs`), and the generated files are rewritten with
  `cargo run -p floti-protocol --bin generate`. A crate test reads
  `shared/ipc.ts` and fails naming any channel that is neither.
- Electron IPC carries only what `channels/boundary.rs` lists as client-only;
  every other call goes over the window's own protocol connection to the
  host. `e2e/boundary.spec.ts` fails naming any channel that crossed. Main
  runs no session, terminal, config reader, content, template or scan service
  of its own; those are the host's.
- The host never opens `desktop.db` or learns Floti's data folder; what only
  `desktop.db` holds, main sends it on `carry:*` (`main/host/own-data.ts`). Main
  owns the window's lifetime and `desktop.db`: `will-quit` releases the database,
  and nothing else closes the store.
- The host owns process lifetime. Every session's and plain terminal's pty and
  process tree is held by the session keeper (`floti keeper`,
  `crates/host/src/keeper`), so a host that crashes takes no session with it.
  Floti never stops the host on its own, except to restart an older local
  host onto a floti that speaks its protocol, whose keeper carries the
  sessions over. `floti restart` does the same when asked, and names what
  would end before it ends anything. What quitting, stopping and reconnecting
  end is in [ARCHITECTURE.md](docs/ARCHITECTURE.md).
- Nothing Floti runs in the background shows a window. On Windows nothing
  starts the host at sign-in; every host start goes through
  `process_tree::start_detached` (no console), and every console program the
  host starts goes through `launcher::windowless` or `process_tree`
  (`CREATE_NO_WINDOW`). `tests/it/console.rs` and the start audit in
  `process_tree/tests.rs` fail otherwise.
- Which panels a session or group has, and which are kept, is the host's
  (`panels`, `groups`). Where they stand is kept per device (`arrangements` in
  `desktop.db`) and never reaches the host. Closing a panel ends no session and
  no terminal.
- A host on another computer is reached through the user's own
  `ssh -o BatchMode=yes <target>`, the command they gave, or `wsl.exe`. Floti
  adds no ssh option, never skips a host-key check, reads or writes nothing
  under `~/.ssh` and, on a computer, holds no SSH secret.
- A phone has no ssh of the user's to borrow, so the phone client is the
  user's SSH client there. It makes its own key in the OS keystore; the
  private half never leaves the phone and is never logged, shown or sent.
  The phone may add its own public key to the host over a sign-in with a
  password the user types for it, which is used once and never kept. It reaches
  the host as a computer does, `floti connect` over that SSH, and pins the
  host key at the first connection, never skipping the check. A phone added by
  a code uses no SSH: it comes to the host's own door on the route, and holds
  the host to the key in the code.
- Do not use `@anthropic-ai/claude-agent-sdk`.
- Floti never renders a session's screen and adds no approval of its own.
  Its hook applies the launch's rules before the agent asks: it allows,
  refuses, or leaves the question to the agent's own prompt.
  The host reads one thing in a session's output, OSC 7501 status reports,
  and lists a plain terminal by the title its program sets; it
  draws no conclusion from screen text, passes every byte on untouched and
  puts nothing between the user and the TUI. No agent runs in an RPC or JSON
  mode in place of its own TUI. A conversation, live or archived, may be
  rendered read-only from the agent's own records, never from its screen.
  A client may show a question the agent is asking with buttons that send
  the keys its backend declares for answering it, only while the host's
  status says the session is waiting on that question.
- Windows, macOS and Linux: links are junctions (`mklink /J`) on Windows and
  symlinks on macOS and Linux; nothing needs elevation; tests use paths with
  spaces. What differs by OS sits behind one interface per concern (in the
  host, each a folder under `crates/host/src/platform`; in the desktop,
  `treeKill` and `isolate.mjs`), with one implementation per OS, and nothing
  outside it branches on the OS. An OS with no implementation yet reports
  Unknown and the feature around it keeps working.

## Credentials and keys

- Never handle or store any agent's credential, or GitHub's. Each agent
  backend lists its credential paths (`credential_paths` in the host's
  `AgentBackend`), and nothing opens them. A sign-in is checked by the agent's
  own status command where it has one, by an artefact existing where it does
  not (for Claude Code `.credentials.json`, `ANTHROPIC_API_KEY`, the onboarding
  record in `.claude.json`), and is Unknown otherwise. Never open those,
  `hosts.yml`, an agent's or GitHub's keyring entry or `GH_TOKEN`, and never
  run a command that prints a credential.
- `~/.claude/sessions` keeps a `<pid>.<sha256>.key` credential beside every
  `<pid>.json`. The host's Claude Code status reader
  (`agent/claude_code/status.rs`) reads `.json` files only; never widen it.
- The `persist:floti-browser` partition holds the user's cookies and logins.
  Cookies are handled only in main (`main/browserCookies.ts`), which keeps
  session cookies by setting them again with an expiry; no cookie's name or
  value is logged or sent to the renderer, the host or an agent tool. The
  only other call on what it stores is `clearStorageData`.
- The plugin secret store (`crates/host/src/plugins/secrets`) is the one place
  Floti keeps a secret of the user's, and only one the user typed into it:
  sealed by this OS's store, refused when it cannot be, never sent to any
  client. Floti never puts a Claude or GitHub credential there.
- The user's login is the access to Floti: it adds no approval, role or prompt,
  and a device that comes over the login is let in whatever its key. The one
  other way in is the host's own door on the route, for a phone the user added
  by a code (`crates/host/src/phones`): there a key is let in only when it is
  on the kept list or comes with a live code, and before the host answers its
  handshake. A code works once, for 10 minutes, and only while the connection
  that asked for it is open. It is a secret: never logged, printed by `Debug`
  or given to an agent, and shown only on the desktop's page and by `floti
  phone add`. That and `floti phone remove` refuse wherever `FLOTI_SESSION` is
  set, which the host sets for every session it starts, a command child's too,
  and never for a plain terminal. A private key is never logged, printed, sent
  to another client or put in a session's environment; logs name a key by its
  fingerprint. Key files are owner-only
  (`platform/private_files`). Keys and Noise sessions come from snow, through
  `floti_protocol::noise`; never hand-rolled crypto.
- The network posture is stated identically in README, docs/PACKAGING.md, the
  network posture comment in `shared/ipc.ts` and SPEC 5; change all four
  together. The host's update check is the only request Floti makes on its own
  initiative, but for the spelling dictionary the app downloads once where the
  system has no checker for the language.
- What is said for Speech dictation (`crates/host/src/speech`) is never kept: no
  sound and no text of it is written to a disk or a log, put in an error or
  printed by `Debug`. The one exception is `speech/samples.rs`: only while the
  user has made the folder `speech-samples` in the host's data folder by hand,
  each dictation's sound, its texts and what they were written with are kept in
  it. Floti never makes that folder and sends nothing of it anywhere. What
  Speech dictation downloads is pinned by size and SHA-256.
- The push relay (`crates/host/src/push`) is contacted only while a phone is
  registered for notifications, and gets only the phone's push address and a
  message sealed for that phone (`floti_protocol::push`). No push address,
  message text or prompt is logged, put in an error or printed by `Debug`.
- Reaching a computer from anywhere (`crates/host/src/route`, `crates/route`)
  is off until the user, or an agent of theirs, turns it on, and off means no
  endpoint, socket or lookup. It leads to two places, and never to a port or place a caller names.
  Whoever comes for SSH proves the address's secret before anything else is
  read or dialled, and is passed on to `127.0.0.1` at the host's own
  `reachSshPort`, where SSH decides who gets in. Whoever comes for the host
  itself is let in by the list of phones or a code, as above, and holds no more
  than a stranger's limits until then. The address is a secret: never logged,
  shown or printed by `Debug`, never given to an agent, and sent only over the
  protocol.

## Browser pane

- `will-navigate` and `setWindowOpenHandler` are denied on every web-contents
  in `main/index.ts`. Browser views are exempted by a `webContents.id` registry
  read inside those guards. Widen the registry, never the guard.
- A panel window is `about:blank`, opened only by a name main gave out
  (`main/panelWindows.ts`), and never has a host connection.
- Every navigation goes through `browserReachAllows` in `@floti/core`, an
  agent's also through `agentReach` and `browserMcpLocalOnly`. `file:` and
  custom schemes are refused there.
- A view can lose its web contents. Reach them only through `contentsOf` in
  `browser.ts`. `registerIpc` wraps every send handler, because a throw there
  is an uncaught main-process exception.
- A native view paints over all DOM, so it hides while anything is drawn over
  it: a dialog or a menu says so to `overlay.ts` in `ui/src/lib`, and a drag or
  a notice over the panes to `suppress` in `app/pageCovers.ts`. Hide a view with
  `setVisible(false)`. The view never enters the top 36px, where Windows draws
  the window controls, except in fullscreen.
- Self-signed certificates are accepted for loopback only, and there is no
  `certificate-error` handler. Downloads are refused and handed to the system
  browser. Every permission is denied but clipboard writing and fullscreen.

## Agent tools

- What a user can do in Floti an agent can too: a feature with controls ships
  with its agent tools, which act through what the user's own click calls.
- The host serves them (`crates/host/src/agent_tools`) on `127.0.0.1` only.
  A request without `Authorization: Bearer` gets 401 before its body is read,
  one announcing a non-loopback `Origin` gets 403, and there is no
  unauthenticated route, not even a health check. Main binds no listener for
  them, mints no token, writes no `--mcp-config` and never serves
  `floti-agents`.
- One token per session, minted at launch and revoked when it ends. A
  session's row keeps the token's SHA-256, never the token.
- A tool family switched off has no route (404), no entry in `--mcp-config` and
  no tool.
- A rule for agents goes in `agent/guidance.rs` or the description of the one
  tool it is about, once, never only in a family's `instructions`: most agents
  do not show those to the model.
- Agent tools are registered per launch (for Claude Code a `--mcp-config` file
  in the session's launch folder, `agent/launch_folder.rs`), never through an
  agent's own add command or global config.
- An agent can read any session's conversation, running, ended or past, with
  `session_read`.
- A limit on what agents may do is added only when the owner asked for it.
- `sessions_list` and `session_detail` never return a session's argv, which
  names the file its token is in, or a child's command line. The shaping types
  (`session/describe.rs`) have no field for them.
- `floti-agents` reaches only the caller's own children. `sessions_send`
  (floti-sessions) messages any other live session the host runs, by its
  session number, through the same queue, under a line naming the sender as
  another agent session, never as the user; it refuses an ended or unknown
  number (never redirecting it), the caller's own children and its parent.
  Nothing an agent sends is typed into a parent, into a session waiting on a
  permission prompt or into a terminal a person has typed in since its last
  turn, and the user's own message from a client waits for a prompt and for
  keys typed after it was sent. No tool returns a session's argv.
- An agent may stop, rename and set the notification level of any session
  (`session_stop`, `sessions_rename`, `session_level`), change every setting,
  and add and remove plugins and profiles. It acts through what the user's own
  click calls, and a toast names it and undoes it (`agent_did`), shown by the
  next window where none is open. No stop key is pressed into a permission
  prompt, and no agent answers one, stops the host (it may restart it, with
  `floti restart` or `desktop_restart`), disconnects a device, adds
  or removes a phone or clears the browser's cookies.
- A session an agent starts or resumes for the user (`agents_start` with
  `standalone`, `sessions_resume`) is the user's: no parent, reached only by
  `sessions_send`, never in a wider permission mode than the agent's own, and
  shown to the user.
- `share_link` and `share_stop` reach only ports of the caller's own session
  tree, and artifacts, and make a link only while the user has `sharePages` on. A
  debugger's port is never shared, whoever asks, and nothing shared outlives
  the host: a share is a foreground command tied to it, never `--bg`. A public
  link is made only when the user or an agent asks for it, never by itself,
  and shows as Public until it is stopped. A server's is never made again
  after it ends; an artifact's, public or not, lasts until it is stopped, and
  the host makes it again at its start.
- The listeners behind the artifacts' links (`features/artifacts/serve.rs`)
  are on `127.0.0.1`, one for the tailnet and one for public links, and serve
  the newest version of what is linked there now, with the headers it has in
  the app. Anything else is a 404: another reach's link, one that was stopped,
  the Markdown a page was made from, another `Host`.
- What the user said about when to notify them comes before any rule in
  `notify_user`'s description. No tool says which phone was told or whether it
  was read.
- Each tool and `floti agent` subcommand a launch may run without asking is
  one allow rule in Floti's grammar, never a wildcard over its siblings,
  and a user's deny rule still wins.
- A host serves a plugin's tools only for a plugin it has itself, on,
  error-free and with its tools on (`HostPluginTools::installed`); a
  client's `agentPlugin:*` changes nothing.

## Plugins

- A manifest change starts in `packages/plugin-sdk`, whose validator Floti loads
  with. The SDK ships what `files` in its `package.json` lists, and nothing it
  ships may reach outside its own folder: run through npx, that folder is a
  cache.
- A plugin page's CSP has `connect-src 'none'`: `floti.fetch` is its only way
  out, to origins the manifest lists and its own service, checked again on
  every redirect hop. `floti.exec` runs only programs the manifest names, with
  an argument array and no shell.
- Frames live outside React (`app/pluginFrames.ts`) and move between slots
  with `moveBefore`; `appendChild` would reload them.
- A plugin's failure shows in its own surface (`PluginFrame`), never in Floti's
  chrome, and never takes Floti down.
- A plugin starts a session or opens a link only from a click in its page (the
  relay checks the window's user activation), and starts a session only once
  the user agrees in Floti's dialog.

## Overlays and templates

- The host composes overlays in each session's launch folder under its own
  data folder, never `%TEMP%`: they hold junctions into real repositories.
- Anything removing an overlay or a shim or walking a template unlinks links
  (junctions on Windows, symlinks on macOS and Linux) and never walks into
  one. `fs.rm` with `recursive: true` has been seen to go through a junction
  and empty the repository folder it points to.
- Launch folders are swept only at start, and only
  where every owning process is provably dead. `EPERM` counts as alive;
  unknown means keep.
- The shipped templates and agents are seeded only where their folder is
  absent, and nothing there is ever overwritten: an edit or a deletion stays.
  A host started with `FLOTI_CONFIG_READ_ONLY` (Floti sets it for `pnpm dev`,
  `dev:live` and every check) moves, seeds and writes nothing in its config
  folder.

## Agent config and session state

- A launch writes nothing in an agent's config directory (`~/.claude` for
  Claude Code, `~/.pi/agent` for Pi): what it needs is a per-launch file under
  the data directory. Floti changes only Pi's `models.json` and
  `settings.json`, and runs Pi's own commands, and only when the user or an
  agent of theirs asks on the Pi page or by its tools. Every other agent's is
  read-only to Floti; the agent's own commands (`/config`, `/mcp`, `/hooks`,
  `/agents`) edit it.
- Session state comes from each backend's own signals, read only: its
  records, Floti's hook run by the agent, or the OSC 7501 reports its program
  writes. Anything that cannot be interpreted leaves the session
  without a state.
- `renderer/src/terminal.ts` and `crates/host/src/session/env.rs` are tuned
  for TUI fidelity (SPEC 8.3), and `ptyEnv` (`main/pty.ts`) is kept to match.
  Terminal preferences are passed into `createTerminal`; never route a setting
  through `term:*`. The palette and contrast options are fixed. `estimateGrid`
  must keep measuring the way xterm does.
- "Could not look" (`null`, painted "Unknown") and "nothing there" (`[]`) are
  never merged.
- Every backend resumes in the directory history recorded. Claude Code's
  transcripts are found by scanning `projects/*` for `<uuid>.jsonl`, never by
  deriving a path.
- `CLAUDE_CONFIG_DIR` moves credentials too, so a session pointed at a fixture
  home cannot sign in.

## Where the data lives

`appMode` in `paths.ts` is the authority; [PACKAGING.md](docs/PACKAGING.md#where-the-data-goes)
has every run on every OS. The dev and check folders (`isolatedBaseFor` in
`scripts/isolate.mjs`) never sit inside the installed app's folder, on any OS.
`pnpm dev --drive` starts only the fake agents and never runs a real agent or
writes the real `~/.claude`; the `dev` skill has the rest.

## Never touch the installed app

`pnpm verify:installer --yes`, `pnpm dist:win` where it feeds that, and
`pnpm dev:live` act on the installed Floti or its data. Run them only when the
owner asks, never as part of a suite. `packaging-check` also runs only on
request.

## Releases and tracking

- A preview is `gh workflow run release.yml -f preview=true` on `main`, with
  no commit. A stable release is a version bump in
  `packages/desktop/package.json` plus a `## <version>` section in
  CHANGELOG.md, merged to `main`. CI does the rest. The `procedures` skill
  has the detail.
- The plugin SDK publishes to npm on its own version: a bump in
  `packages/plugin-sdk/package.json` merged to `main`. A change to the SDK
  reaches plugin authors only with that bump.
- Work is tracked outside the repository. Nothing in the repository refers to
  a task by id.
- Machine-specific facts go in `CLAUDE.local.md` (gitignored). No personal path
  or name may appear anywhere in the repository; `pnpm packaging-check
  --only=audit` checks that, when asked for.
