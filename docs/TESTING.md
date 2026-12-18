# Testing Floti

Floti's tests come with the repository so that anyone working on it can ship
with confidence. There are three tiers of test, plus a set of diagnostic tools
that are not tests. A test sits in the lowest tier that can show what it
checks.

| tier | tests | with | how many |
|---|---|---|---|
| unit | one module's logic, in process | the disk, processes, network and clock faked; an in-memory database | most tests, milliseconds each |
| integration | how the parts meet the OS and each other: ptys, process trees, the host over its socket, links on a real file system, the database file | real processes and temporary folders where meeting them is the point, and the fake agents (never a real one) | fewer, up to seconds each |
| end to end | the main workflows, on their happy paths, through the built app | Playwright for Electron | very few: one per workflow |

| tool | runs | command |
|---|---|---|
| vitest | the TypeScript unit and integration tests | `pnpm test` (part of `pnpm check`), with coverage |
| cargo-nextest | the Rust unit and integration tests, of the Floti protocol crate (`crates/floti-protocol`) and host (`crates/host`) | `cargo nextest run --workspace`, and `cargo test --doc --workspace` for doctests |
| Playwright | the end-to-end tests | `pnpm test:e2e` |

**Speed budgets run only locally, on request, at the end of an effort.** A
test that holds code to a time (a p95 or latency limit, "within N ms", a
throughput floor) measures the machine as much as the code, and on a shared CI
runner it fails for nothing and holds up a release. So no speed budget runs in
`pnpm test`, `pnpm check`, a Rust test run of the gate or any CI workflow.
`pnpm test:speed` runs every one of them, and only them: the TypeScript ones
are `*.speed.test.ts` files, which `vitest.config.ts` leaves out of every
project and `vitest.speed.config.ts` runs one at a time; the Rust ones sit in
a `speed` module of a crate's unit tests, marked `#[ignore]`, and
`cargo nextest run --workspace --lib --run-ignored only -E 'test(/::speed::/)'`
runs them. Run it after a change that could make something slower, at the end
of the effort, when asked. A wait bounded by the shared patience is not a speed
budget: it fails only on a hang, and stays in the gate.

CI runs the unit and integration tests, as `pnpm check` and the host tests, on
Windows, macOS and Linux runners on every push to `main` and every pull
request: `pnpm check` from the release workflow, which calls `ci.yml`, and the
host tests from `host.yml` when the change touches what the host builds from.
A push to any other branch runs no workflow, because nobody reads that answer;
`gh workflow run ci.yml --ref <branch>` (or `floti.yml`, `host.yml`) runs one
by hand, as a worker short of memory does to build on CI. A failure on any
one fails the run and, from the release workflow, stops the release; the
owner reads CI on all three before a release. A branch merges on the tests for what it changed,
run once locally by its worker, and a review that reads their results: nobody
waits on CI to merge. The end-to-end tier runs locally only, never in CI.

**While building, run only the tests for what changed**: the test file beside
the code (`pnpm vitest run <file>`), the host's tests in the one test binary
that holds them (`cargo nextest run -p floti-host --lib -E 'test(<name>)'` for
a module's tests, `--test it -E 'test(<module>::)'` for one file of
`crates/host/tests/it`), and `pnpm test:posix <file>` for code that differs by
OS. A crate's integration tests are one binary, `it`, with a module per file
in `tests/it`, so a change under `src` relinks one test binary rather than one
per file. A filter only chooses which tests run after the build:
`cargo nextest run -p floti-host <filter>` compiles and links every test
binary of the crate first, which costs minutes and several gigabytes of
memory. `cargo check -p <crate>` finds compile errors without linking
anything. A test that passed is run again only once the code it covers has
changed. A full suite, every test of every crate and package, `pnpm check`
and `pnpm test` included, is a regression check that runs on CI, on every
push to `main` and every pull request and on all three OSes, and nobody runs
one locally unless the owner asks. A review reads the worker's commands and results, and runs only a test
it doubts or one the worker skipped. Nobody waits on CI to merge.

An agent's session enforces this. `.claude/settings.json` runs
`scripts/test-scope.mjs` before every shell command an agent sends, and it
refuses one that runs a whole suite: `pnpm check`, `pnpm test`, a vitest run
that names no file, `cargo nextest run` or `cargo test` that names no test
binary, and any end-to-end run. The refusal names the command to run instead.
When the owner asks for a suite, the command sets `OWNER_ASKED_FULL_SUITE=1`.
CI and a person's own terminal never run the hook.

**Unit and integration tests validate the work; end-to-end tests run only
before a stable release is cut.** An end-to-end run builds the app and drives it,
which costs minutes and a great deal of memory. `pnpm test:e2e` runs as a step
of cutting a stable release (the `procedures` skill) and at no other time: not
for a preview, never while
building, to check a fix or to finish a task.

Floti is a local app, so nearly everything can be shown by a unit or
integration test. When an end-to-end run catches something, the tiers below
it had a gap: add the unit or integration test that fails for it, then fix
it. An end-to-end run that keeps sending work back means those tiers are not
good enough. Only what needs the whole app running stays an end-to-end test.

`packages/desktop/test/old-name.test.ts`, part of `pnpm check`, fails naming
every tracked file, line and path that says the name Floti had before, with
no allow list: that name is not used in this repository.

The protocol crate generates JSON Schema and TypeScript into
`crates/floti-protocol/generated/`. A test fails when those files are out of
date and names the command that rewrites them:
`cargo run -p floti-protocol --bin generate`. The generated TypeScript is
checked under the repository's strict settings with
`tsc -p crates/floti-protocol/generated/tsconfig.json`. Crate tests write only
to temporary directories.

The crates' tests run under cargo-nextest (`cargo install cargo-nextest
--locked`), which runs each test in a process of its own, so no test depends on
another having run first in the same process. `.config/nextest.toml` holds its
profiles: a test still running after a minute is named each minute and ended
after five, and CI's `ci` profile runs every test even after one fails and
never retries one. nextest does not run doctests; `cargo test --doc
--workspace` does. `cargo test` still runs everything, one process per test
binary.

The host's tests get their support from `crates/host/src/testkit.rs`, which
the crate's own tests turn on through its `testkit` feature: `TestDirs`, a
temporary tree with spaces in its paths holding a home, data, log, config and
runtime folder; `unique_name` for a pipe or socket no other test is using;
`RunningHost`, a host serving on a thread and runtime of its own; and the fake agent. A
`TestDirs` names the test process in a `test-owner` file at its root
(`testkit/owner.rs`), and every fake started in it exits once that process is
gone, so a test that crashed or was killed leaves no fake running. Every
folder and socket a host test uses is in a `TestDirs`, never the real
`%LOCALAPPDATA%`, Application Support, XDG data folder or `~/.config/floti`,
and no test registers anything to start at sign-in.

A host test leaves nothing behind, and the testkit enforces it rather than
each test remembering to. A `TestDirs` that cannot remove its tree because
something the test started still has a file in it open fails that test,
naming the folder; Windows refuses to remove an open file, so that is where
such a test fails. A struct holding a `TestDirs` declares it last, since
fields drop in order. A test that starts a host in-process uses `RunningHost`
and ends with `stop(..).await`, which ends the host's sessions and lets go of
its store. Dropping one unstopped, a panicking test's unwind included, stops
it the same way and waits for it before the `TestDirs` goes, so a failing test
leaves nothing behind and fails with its own message; a test that ends without
stopping its host still fails, saying so, once the host is stopped.
`crash().await` ends an in-process host as a crash would and returns only once
its socket can be bound again, as a crashed process's can: on Windows a pipe
outlives its runtime while anything holds a handle of that runtime, and a host
started meanwhile would be refused as one already running. A test that kills the
`floti host` executable kills that process alone, as a crash would: the host
takes everything it started with it (a job object on Windows, a guard process
on macOS and Linux). The test lists those processes before the kill
with `process_tree::descendants` (testkit only) and checks they have all
ended, ending any that has not so it cannot outlive the test.

The fake agent (`crates/host/testkit/fake_agent.rs`, the `floti-fake-agent`
binary) is a stand-in for any program a session runs, written in Rust so the
session and host tests need no Node. Each run records its arguments, folder,
variable names, children and every line it read to `<pid>.json` in the folder
`FLOTI_FAKE_AGENT_LOG` names. `--fake-print=<hex>` writes bytes at start,
`--fake-child[=<ms>]` starts a child of its own, `--fake-gui-child[=<ms>]`
starts `floti-fake-gui` (`testkit/fake_gui.rs`) as one, `--fake-listen[=<ms>]`
starts one that listens on a TCP port on 127.0.0.1 the OS picks and records
the port as `listening` in its own record (it runs `--fake-serve=<ms>`), for
the processes-and-ports tests, `--fake-exit=<code>` exits; otherwise it
answers each line with `echo: <line>`, and `/exit <code>`, `/print <hex>`,
`/child` and `/gui-child` do the same at its prompt. `/serve <port>` starts a
child serving HTTP on 127.0.0.1 at that port (the OS picks one for 0) and
writes `serving <port>`: a GET is answered with `fake dev server: <method>
<path>`, a POST with its body, byte for byte, for the forwarded-port tests
(`tests/it/forwards.rs`). `/flood <n>` writes `n` numbered lines at once, then
`flood done`, for a client that falls behind.
`floti-fake-gui` is built for the Windows `windows` subsystem, so there it has
no console and the pseudoconsole closing does not reach it, as with a GUI app
or a tool a CLI starts with its window hidden; elsewhere it is an ordinary
program. `--fake-tick=<ms>` writes `tick <n>` on that interval, for output
made while no client watches.
It, and every child it starts, exits once the test process that owns it is
gone: the one the `test-owner` file nearest above its record folder names.
That is the test process, never the fake's parent, so a session that leaves
its agent running when it is closed still leaves it running while its test
does, and the test that says it must not fails.
An integration test gets one with `fake_agent!(&dirs)`, and
`FakeAgent::backend` runs it as an agent backend that resumes with
`--resume <id>`.

An agent backend (`crates/host/src/agent/`) is tested against its CLI's fake
in `test/fake-agents`, the same file the app's E2E tests use, run under Node:
`agent/claude_code/tests.rs` launches and resumes through
`test/fake-agents/claude-code.mjs` and asserts on its run log, with the config
folder, home and data folder in a `TestDirs`. Those tests carry core's Claude
Code cases (launch, resume, overlays, agent tool registration, session
records, history, config files, sign-in) with the same inputs and
expectations. `agent/tests.rs` checks the trait's own rules with backends
made in the test, among them one that only runs a program. An E2E test of the
desktop against a backend waits until the desktop talks to the Rust host.

Remote Control is the one thing the two fake agents of `test/fake-agents`
differ on. The fake `claude` takes `--remote-control [name]` as the real CLI's
parser does (a name is optional) and records what it was given as
`remoteControl` in its run log: the name, an empty string for the flag alone,
`null` for a run without it. The other fake agent has no Remote Control and its
backend declares none, so a child started on it is the case of a backend
without. `crates/host/tests/it/agents.rs` starts a session from a profile with
Remote Control on and reads each run's log for the name it ran under, down to
a grandchild's whole line, and for the child on the other fake that runs
without and is said to; `crates/host/tests/it/notices.rs` connects one client at
protocol 2.1 and one at 2.0 (`TestClient::connect_at`) to the same host.

The host process itself is tested in `crates/host/tests/it/host.rs`, through
`TestClient` (`testkit/client.rs`): a protocol client that connects on the
local socket, runs the Noise handshake as the testkit's device, pinned to
that host's key, says `hello`, makes typed requests and reads a session's
terminal, granting credit as it reads; after `withhold_credit` it grants
none until `grant_withheld`, as a client on a link too slow to keep up, and
reads nothing more from its socket until a test reads it again (`read_more`
takes the next message that comes). The host serves any key that
completes the handshake, so the device simply connects: `RunningHost`
records where its host keeps its key, and `record_test_host` does the same
for the executable, so a test connects with an endpoint and its
capabilities alone. A test that needs devices of its own makes them with
`TestClient::new_device` and connects with `connect_as`, `connect_device`
or, as `floti connect` does from another computer, `connect_device_away`.
`attached_devices.rs` tests the attached list and Disconnect: an unseen key
served every request, a device with several connections as one entry that
leaves with its last, Disconnect closing every connection of a key with its
sessions still running, the retired device channels answered as unknown,
and the files an earlier version kept deleted at start.
`noise_sessions.rs` tests the handshake itself: what
crosses the socket, read through a tap that relays one endpoint to another,
and clients that misbehave, built as raw sockets from the protocol's Noise
layer, against the executable, whose log is `host.log` in the `TestDirs`
logs folder (`TestDirs::host_log`): `floti host` points its own standard
error there, so the pipe a test gives it stays empty. The log's own tests
run the executable too: a host made to panic or to fail an allocation by a
marker in its data folder that only a test build reads
(`TestDirs::crash_host_at_start`) leaves the message after its start line,
and a log past a limit the test sets (`TestDirs::with_log_limit`, another
such marker) is rotated at start; rotation as lines are written is tested in
`host_log/tests.rs` with a stand-in for standard error. The stalled
handshake, and the connections that finish it and never say `hello`, run on
a deadline of their own (`TestDirs::with_handshake_deadline`, a marker in the
data folder that only a test build reads, which sets the handshake's deadline
and the hello's); the real deadlines' lengths are stepped on tokio's paused
clock in `server/connection/tests.rs`, where the wait for `hello` runs over
in-memory pipes after a real handshake. Most tests run a `Host` in the test
process on a `TestDirs`; the ones about the executable (one instance per data
folder and socket, the SSH refusal, Ctrl+C and SIGTERM, a killed host) run the
built `floti host` with `FLOTI_DATA_DIR`, `FLOTI_RUNTIME_DIR` and the other
folder overrides pointing into the `TestDirs`, `SHELL=/bin/sh`, and the SSH
variables removed. On Windows, Ctrl+C is delivered as `CTRL_BREAK` to the
host's own process group, the only console event one process can send
another. Every test ends every process it started and checks that each
process tree is gone.

What a client browses around its sessions is tested through `TestClient`
against a `RunningHost`, one file per feature in `crates/host/tests/it/`:
`discovery.rs`, `settings.rs`, `profiles.rs`, `templates.rs`, `content.rs`,
`files.rs` and `highlighting.rs`, with the processes-and-ports pass in
`resources.rs`. For discovery, profiles, templates, content and history
those files hold only the wiring: each operation once through a real
host, and each way an answer or an error crosses the protocol. The cases
about a rule (what a scan finds, what a profile's YAML may say, what a
template name may be, how a note renders, what a transcript indexes as) are
unit tests beside the code, in
`src/workspace/{discovery,profiles,templates,content,render}` and
`src/history`, calling it directly on a folder the test made. A new case
about a rule goes there. A test that needs a repository makes one with
`GitRepo` (testkit), which commits with a fixed author and date and none of
the machine's git configuration. One that needs a link makes it with
`link_folder`, a junction on Windows and a symlink on macOS and Linux, and
checks that every file at its target is still there afterwards.
`highlighting.rs` takes its languages from the host's own tables and from
`packages/ui/src/lib/languages.ts` when it runs, so a language the app names
and the host does not highlight fails it.

The agent tools listener is tested at three levels. `src/agent_tools/tests.rs`
drives the listener with families made in the test: loopback only, 401 before
the body is read, 404 for a family switched off, Origin refused, one token
per session. `src/server/session_tools/tests.rs` calls floti-sessions on a
world made in the test, for what a real host cannot be put in on demand (a
listing not ready yet, a token whose session is not live). And
`crates/host/tests/it/agent_tools.rs` runs a `RunningHost` with sessions on the
fake agent (`FakeAgent::backend(..).with_agent_tools()`, which takes agent
tools as Claude Code does) and the fake `claude`, reads each session's URL
and token out of the `--mcp-config` file it was launched with, and calls the
listener over HTTP as a session would: registration and the launch folder,
revocation at exit and at stop, the settings switch, the sweep at start, and
what `sessions_list` and `session_detail` answer, with nothing of another
session's conversation in any answer. Its floti-browser tests attach a
`TestClient` that declares `browser` and listens on `agentBrowser:call`, in
place of Floti's window, and answer each call it is sent: the tool table a
session lists, a call carried to that client and its answer handed back, no
family for a launch with no browser attached, a call failing at once when
the client leaves, and the refusals on the route. Its floti-sessions test
compares what a session lists with `src/server/session_tools.json`, the table
the desktop reads too.
`crates/host/tests/it/host_plugin_tools.rs` covers the plugin tools the host
serves: a plugin of the test's own, its background module answering its tools
with the caller it was told, painting a badge and a status item at load and
fetching from its Node service on demand, with no client attached during the
launches and calls; the plugin turned off, removed and with its tools off;
and an `agentPlugin:offer` and `agentPlugin:answer` taken and changing
nothing, with no call sent to the client. The browser relay
(`src/server/features/agent_browser.rs`) has unit tests with no listener.

`crates/host/tests/it/os_conditionals.rs` fails, naming each `file:line`, when a
compile-time OS conditional (`cfg(windows)`, `cfg!(unix)`, `target_os` and
the like) appears outside `src/platform/mod.rs` and the per-OS
implementations of the platform concerns (`startup`, `socket`, `folders`,
`process_tree`, `process_table`, `links`, `launcher`, `private_files`,
`secret_seal`). Behaviour that differs by OS goes behind one of those
interfaces, with an implementation for each OS. `private_files` is tested by
what the OS reports for a written file: mode `0600` on macOS and Linux, and on
Windows a protected access list with one entry, the current user's, read the
way the pipe's is; each with a control file made the ordinary way that the
check rejects.

The plugin runtime is tested the same way, one file per part in
`crates/host/tests/it/`: `plugins.rs` (folders, the registry and settings),
`plugin_secrets.rs`, `plugin_runtime.rs` (the isolates: globals, imports,
timers, BroadcastChannel, crashes, endless loops, tool calls),
`plugin_exec.rs` and `plugin_fetch.rs`, and `plugin_background.rs`, which
adds a plugin like the sample plugin to a `RunningHost` and drives its
background script end to end over client connections. They carry today's
`desktop/main/plugins` cases with the same inputs and expectations. Each
plugin is a folder a test writes into its `TestDirs` with
`TestDirs::plugin_folder`, its background a script in the test. A script is
read where a user would see it, by the status item and badge in every
client's `plugins:changed` push, or, where there is no channel for it yet (a
session's tool call, a plugin's own log), through a registry and an
`IsolateRuntime` the test builds the way the host does. The program a
manifest's `exec` names is `floti-fake-program`
(`crates/host/testkit/fake_program.rs`), which reports its arguments, folder,
chosen variables and standard input as JSON, and can start a child, write a
pid file, write a flood of output, sleep and exit with a code. `floti.fetch`
goes to a plain HTTP server the test starts on `127.0.0.1:0`, or a TLS one
with a self-signed certificate made for that file alone, which records every
request it is sent; nothing a plugin test does leaves the computer.

No host test touches the user's credential store. Every `TestDirs` marks its
data folder, and a host built with the testkit seals plugin secrets with a key
file inside a marked folder (`TestDirs::without_secret_store` makes it a
computer with no store instead); a production build never reads the marker.
The Windows seal (DPAPI) has round-trip tests of its own, which store nothing;
the Linux one is tested only where there is no session bus, where it reports
that sealing is unavailable. The name of the macOS and Linux store entry, the
installed host's and each moved data folder's own, is tested as plain logic on
every OS and touches no store.

## Running them

```bash
pnpm test                          # every vitest project, with coverage
pnpm vitest run --project ui       # one of core, ui, desktop, sdk, sdk-svelte
pnpm vitest run <file>             # one file, while building
pnpm test:posix                    # the POSIX code's tests: under Linux in WSL on Windows, natively elsewhere
pnpm test:posix <file> ...         # the same, for these files
pnpm test:e2e                      # builds, then runs every workflow
pnpm test:speed                    # the speed budgets, TypeScript then Rust; on request only
pnpm --filter @floti/desktop exec node scripts/playwright.mjs test -c e2e panes   # one spec, after a build; the wrapper keeps Playwright's cache out of the temp folder
cargo nextest run --workspace      # every crate's tests; CI adds --profile ci
cargo nextest run -p floti-protocol   # the protocol crate, its ipc.ts coverage and generated-file check included
cargo nextest run -p floti-host    # the host, with the fake agents (Node on PATH)
cargo nextest run -p floti-host --lib -E 'test(<name>)'   # matching unit tests, building only the library's test binary
cargo nextest run -p floti-host --test it -E 'test(<module>::)'   # one file's tests in crates/host/tests/it, building only the integration binary
cargo check -p floti-host --all-targets                   # compile errors in the host and its tests, linking nothing
cargo test --doc --workspace       # the doctests, which nextest does not run
cargo run -p floti-protocol --bin generate                      # rewrite the generated schema and TypeScript
pnpm exec tsc -p crates/floti-protocol/generated/tsconfig.json  # the generated TypeScript under strict settings
node scripts/test-leftovers.mjs pnpm check                      # runs a test command, then fails for anything it left behind
node scripts/test-leftovers.mjs cargo nextest run --workspace   # the same around the host tests
```

`scripts/test-leftovers.mjs` is the check CI runs after `pnpm check` and after
the host tests, on every runner. Around a command it runs it, then lists each
test temp folder (`floti-test-*`, a vitest or Playwright run's root,
`floti test *`, `floti world-*`, `floti-test-posix-*`) the
command left in the temp folder and each process of a kind tests start
(`floti*`, Node, shells, `conhost`, Electron, Xvfb) that the command started and is still
running, with its pid, name and command line. It exits with the command's
status when the command failed, 1 when it left anything, and 0 otherwise.
It reports only what appeared while the command ran, so other sessions and
earlier runs' folders never fail it, and it deletes and ends nothing itself.
CI takes the two halves as steps of their own: `before <state-file>` ahead of
the tests and `after <state-file>` behind them. `before` makes a mark for the
step and hands it to the later steps through `GITHUB_ENV`, as
`TEST_LEFTOVERS_MARK`; the local command puts it in the command's environment.
On macOS and Linux a process the tests left is adopted by init, launchd or a
subreaper, which also starts the machine's own daemons, so an adopted process
counts only when it carries the mark or runs inside a test temp folder or the
checkout (the host starts its sessions and plugin programs with a cleared
environment, in a test folder). A Windows orphan names its dead parent, which
is enough there.

## Windows, macOS and Linux

Every test runs on all three, and a test that only holds on one says so with
`it.runIf(process.platform === ...)` and a comment naming why: a drive letter,
a `.cmd` shim, a file system that folds case. Paths a test hands the code are
absolute on the OS it runs on. Links to folders are made with `linkFolder`
(`test/links.ts`), a junction on Windows and a symbolic link elsewhere, as
overlays make them. The fake `claude` is a `.cmd` shim on Windows and an
executable `sh` script elsewhere (`writeFakeClaude` in `test/world.ts`), and a
world's root is a real path, because on macOS the temporary folder is reached
through a link.

A temporary folder is not always its own real path: macOS's is under `/var`, a
link to `/private/var`, and a GitHub Windows runner's TEMP is the 8.3 alias
`C:\Users\RUNNER~1\...`. Code that checks one path is inside another resolves
both before comparing them, and its tests reach the folder through a link
(`linkFolder`) and, on Windows, through its 8.3 alias (`shortPath`, also in
`test/links.ts`). To run tests the way those machines do, set TEMP and TMP to a
short alias on Windows, or point TMPDIR at a link to a folder - from Windows,
`TMPDIR=/tmp/<link> WSLENV=TMPDIR pnpm test:posix <files>`.

The code that differs by OS - the processes-and-ports pass, ending a
process tree, the data directories and node-pty's spawn-helper mode -
has its tests run where that code is the POSIX one by `pnpm test:posix`
(`scripts/test-posix.mjs`):

- **On macOS and Linux** it runs those test files natively, in the checkout.
- **On Windows** it runs them under Linux in WSL. It mirrors the working tree
  into `~/.cache/floti-posix/<checkout>` inside WSL with `rsync` (no
  `node_modules`, `.git` or build output), runs `pnpm install
  --frozen-lockfile` there when `pnpm-lock.yaml` has changed since the last
  install, and runs the tests in that copy. The copy is Linux-side because a
  tree under `/mnt/c` has Windows native modules and no POSIX links or
  permissions. WSL needs Node 22 or later, on `PATH` or under
  `~/.local/node` (no `sudo` needed), and `rsync`; pnpm is the version
  `package.json` pins, through `npx` when it is not installed.

Files given on the command line replace the default set, so any test can be run
under Linux the same way.

## Unit and integration tests

vitest runs five projects (`vitest.config.ts`):

- **core** - `packages/core`, in Node: unit tests of its logic, and
  integration tests of the code whose job is the file system (discovery,
  content, files, templates and the store's database file) against real
  temporary folders, links and git repositories. A store test about rows uses
  an in-memory database; only one about the file itself opens a file.
- **ui** - components in `packages/ui` and modules in the renderer, in jsdom
  with Testing Library. Find elements by role and accessible name. jsdom does
  no layout, so anything about where something lands belongs in the tier
  below.
- **desktop** - main-process services, in Node. `vi.mock('electron')` with
  `test/electron.ts` stands in for Electron; ptys are real and run the fake
  `claude`. The faked app's folders are in the run's root (below).
  `sessions.test.ts` is the example. What only Chromium can show runs the
  real Electron binary instead, hidden, on a fixture main script bundled with
  the shipped module and a user-data folder under the run's root, through
  `test/electron-fixture.ts`: `test/browser-sign-ins.test.ts`, for the cookie
  store across a restart, and `test/browser-favicons.test.ts`, for
  `net.request` at a redirect. A fixture that fails shows its exit code or
  signal and the end of its stderr. On Linux with no display each fixture
  gets a private Xvfb (the `xvfb` package), which exits when the fixture
  disconnects or the test's worker is gone, and its OS sandbox stays on. Where the
  OS refuses the sandbox (Ubuntu 23.10 and later refuse unprivileged user
  namespaces, and an install leaves `chrome-sandbox` unprivileged), Electron
  aborts naming the helper; the Linux CI job makes `chrome-sandbox` root's
  with mode 4755 before the check, and so can a developer on such a system.
- **sdk** - the plugin SDK in `packages/plugin-sdk/test`: its validator,
  schema and command in Node, the package as npm publishes it, and its React
  and Vue helpers in jsdom against the fake bridge in `test/bridge.ts`.
- **sdk-svelte** - a compiled Svelte component reading the SDK's stores, in
  jsdom. Apart from `sdk` because it resolves Svelte's browser build.

Every project runs one global setup, `test/run-root.ts`, set in the root
config, which every project extends. It makes the run's root, a
`floti-test-*` folder in the OS temp folder, and points `TMPDIR`, `TEMP` and
`TMP` at it before any worker starts; the workers are forked with that
environment, so every temp folder a test, the code under test or a process
either starts makes is in the root, by construction, a world (`createWorld`)
and a store test's file included. The teardown, which runs in the main vitest
process and so outlives a worker that crashed, puts the variables back and
removes the root. The root keeps the path the OS gives its temp folder (macOS's
`/var`, a runner's 8.3 alias), not its real path.
`packages/desktop/test/run-root.test.ts` shows it, crash included: it runs a
vitest run of its own (`packages/desktop/test/crash-run/`) whose
test makes a world, starts the fake `claude` in a pty and kills its worker,
and checks the root, the world and the fake are gone afterwards. Playwright's
global setup (`e2e/run-root.ts`) takes the same root for the end-to-end run.

Tests live beside the code as `*.test.ts` or `*.test.tsx`. Logic tangled with
Electron or React moves into a module that can be tested on its own, as
`core/layout/panes.ts` was for the pane layout. The tier runs in seconds and
touches no network, no real `~/.claude` and no real `claude`.

Helpers for the desktop project live in `packages/desktop/test/`:

| helper | gives a test |
|---|---|
| `world.ts` | a temporary home, data directory, fake CLIs and two git projects |
| `electron.ts` | the `electron` module, with windows, dialogs and the network inert |
| `browser-electron.ts` | WebContentsView, its web contents and the browser partition, whose events the test raises |
| `electron-fixture.ts` | a fixture main script bundled and run on the real Electron binary, and its report |
| `hosted.ts` | a session host running in a world |
| `history-fixture.ts` | `history.jsonl` and transcripts written as the CLI writes them |
| `overlay-world.ts` | a workspace with overlays, and shims held by live or exited processes |
| `mcp-client.ts` | a minimal MCP client for the agent endpoint |
| `self-signed.ts` | a self-signed certificate minted at run time |

A test-only helper that has to live under `src` - the renderer's tsconfig
cannot reach `test/` - is named `*.testkit.ts` or `*.testkit.tsx`, and coverage
skips it. The renderer's fake of the preload bridge is `app/bridge.testkit.ts`.

Two traps: `user-event` hangs under fake timers (its async wrapper waits on a
real `setTimeout`), so a test on fake timers uses `fireEvent`; and jsdom has no
`ResizeObserver`, `scrollTo` or `execCommand`, so a test that needs one stubs
it (`CodeEditor.testkit.ts` has them).

## Coverage

`pnpm test` measures coverage over `packages/*/src` (the diagnostic drivers and
their spike page excepted), prints a summary and writes an HTML report to
`reports/coverage`. The thresholds in `vitest.config.ts` are a fixed floor of
70% (branches 68%); a run below them fails, and nothing raises them
automatically. A targeted `vitest run` measures nothing, so it never trips them.

## End-to-end tests

`packages/desktop/e2e/`. One test per user workflow, on its happy path; detail
belongs in the tier above, so keep this one small. They run only before a release
is cut. A refusal or an edge case is
tested here only when nothing but the real app can show it: a native view drawn
over the window, or Electron's own guards on a page.

| spec | workflows |
|---|---|
| `sessions` | a session from start to end, taking input and the pane's size and drawn once after a reload; quitting asks first, and End sessions and quit ends every session, what it started, the host and its bridges, with the sessions pane showing a session's process tree and ports as the host read them; a tab closed keeping its session, opened again from the sessions pane with its screen, renamed and ended with confirmation, and a session not open here ended from the sessions pane; a word copied from a session and pasted back into it once; a link Ctrl+clicked in a session that has the mouse |
| `host-sessions` | closing the window asks first, and Quit and keep sessions running leaves the sessions in the host, the next start bringing back this device's tabs, panes and split with their screens and input; Settings' Stop host; Floti killed outright, its sessions running on and reattached with nothing offered back; the host dying, a new one started and the tab taking its session back running |
| `panes` | two sessions side by side, the waiting one marked; a tab dragged to a pane's side or middle; a divider dragged, the arrangement surviving a restart |
| `terminal` | a terminal tab per shell, opened from Ctrl+N or a pane's `+` and ending with its tab; a project's own terminal drawn again after a reload |
| `newtab` | a pane's `+` opening a session, a profile session or a browser tab in that pane |
| `sidebar` | clicking a tab points an open sidebar at it and leaves a put-away one put away; the rail opens it |
| `settings` | the gear opens Settings as a tab with its sections, Ctrl+Tab walks every tab from inside a terminal, and a setting changed there survives a restart |
| `launcher` | Ctrl+N, a folder typed, a profile and mode picked there; a conversation reopened in the pane beside; a new workspace ending in a session |
| `profiles` | a profile made in the form, saved in the host, starting with its overlay, name and opening prompt |
| `history` | an ended session in History without a refresh, its archive read in a tab with nothing of it in `desktop.db`, found by what was said, and resumed where it ran |
| `own-data` | what only `desktop.db` held copied into the host, and History and the archived conversation showing it |
| `files` | a file opened from the tree beside its session, its changed lines counted, its line numbers to the bottom, and the view following the session's next edit; Ctrl+P, and the hand-offs to VS Code, Explorer and the clipboard |
| `notes` | a note rendered and its wikilink followed; a note edited beside its preview, its draft kept behind another tab, and saved; Ctrl+Shift+F finding a note; an HTML artifact framed with no reach |
| `browser` | browsing; the security posture; a cookie surviving a restart; find in page; the browser's keys with the caret in the page; the address list and the menu drawn over the live page in the menu layer; clipboard writing and fullscreen; the page standing down while a divider or the Browser tab is dragged |
| `agent-tools` | a session drives a browser tab of its own through its own token, and loses its tools when it ends; a page the user shares with a session, read and driven until the share is taken back or the session ends |
| `plugins` | the sample plugin, against a server of its own: its background module, read through what it does (the badge, the status bar item, a command's effect, the tools' answers), a secret it asks for, its panel, badge, status and a tab with parameters, its pages on `floti-plugin://sample/` with `window.floti`, and `floti.fetch` held to the manifest's origins on every redirect; Floti's shortcuts from inside a plugin page and its commands from Ctrl+Shift+P; a crashed plugin page and Reload; a folder added in Settings, kept across a restart, and turned off and on; a session calling the plugin's tools through the host, answered by its background module, and losing them when they are turned off in Settings; a page strip; a plugin page starting a session and opening a link from a click |
| `boundary` | every channel a workflow uses crosses only as `channels/boundary.rs` allows: the launcher, sessions and terminals; history; the Files view, a note and the profile form; plugin pages, a tool called by a session, and the Browser tab |

- **Each test gets a world** (`test/world.ts`): a temporary root with a space in
  its path, in the run's root, named owner of its fake agents (a `test-owner`
  file holding the test process's pid), holding a home directory with its own `.claude`, the fake `claude`
  (a `.cmd` shim on Windows, an `sh` script elsewhere), two git projects, and the app's data
  directory (`PORTABLE_EXECUTABLE_DIR`). Settings are seeded through the app's
  own store before it starts: the projects folder scanned, the fake `claude`
  chosen, first run done (no walkthrough), the update check
  off; `e2e/walkthrough.spec.ts` seeds a first start instead. Nothing reaches the network, a
  real `~/.claude` or the installed app. The world is removed only once
  everything it ran has exited (`worldProcesses` in `e2e/desktop.ts`: each host
  and session keeper by the pid the host logs, each fake `claude` by its
  record), because Windows will not delete a file a live process holds. A
  test that leaves something running fails there, naming the pids.
- **The desktop's copies and pastes use a clipboard of the run's own**
  (`FLOTI_RUN_CLIPBOARD`, `desktopClipboard` in `main/clipboard.ts`), held in
  main and read by `runClipboard`. The system clipboard is one for the whole
  desktop: a run on it would overwrite what the person at the computer
  copied, and any program holding it open would fail the run. How a copy
  gets through a contended system clipboard is `clipboard.test.ts`'s. A
  browser page's own clipboard write is Chromium's, and is checked on the
  system clipboard, put back as it was.
- **One project**, `in the local host`: sessions, terminals, discovery, setup,
  templates, notes, files and the plugins registry are the local host's.
- **`e2e/desktop.ts`** has the `test` fixture (`world`, `desktop`, `relaunch`) and
  the helpers: `startSession`, `typeLine`, `terminalText`, `claudeRunIn`,
  `processAlive`, `runClipboard`, `menuLayer` (the browser's menu layer, where
  its menus and address list are drawn), and for quitting `closeWindow`,
  `answer` and `closeKeepRunning`.
- **Find elements by role and accessible name**, as a user sees them. Two
  exceptions, both read-only: terminal text comes from
  `window.__flotiTerminals()`, because xterm paints to a canvas; and a pane's
  "needs you" state is `data-pane-attention`, which has no ARIA equivalent.
- **The browser pane's page** is a native view, not part of the window's DOM.
  Once it has loaded a page, it appears in `app.windows()` as a page of its
  own.
- **A plugin's page** is a frame of the window: `e2e/plugin-fixture.ts` copies
  the sample plugin into the world, registers it, starts its server, and finds
  a page with `pluginFrame`, on `floti-plugin://sample/` unless a test names
  another origin. The sample's background is a module the host runs, which no
  window frames, so a test reads it through what it does. `test:e2e` builds
  the sample first. Once a plugin
  frame's process ends, Playwright counts the whole window as crashed and will
  not drive it again, so the crash test drives the window through the main
  process instead.
- Wait on conditions (`expect`, `expect.poll`), never on sleeps, and with the
  config's timeout, never one of their own (see "Waiting" below).

## The fake agents

Every agent backend has a fake CLI in `test/fake-agents/`, one file per backend
named after its id, sharing `common.mjs`. A fake does what Floti can
observe of the real CLI and nothing more, and it is strict where the real one
is: tests never launch a real agent. Every `floti` a host test starts, and
every program that starts one (a fake transport), is built by
`TestDirs::floti_command`: its folders and home under the test's tree,
`LOCALAPPDATA` there too, and a `PATH` without any folder that holds a real
agent's program (`path_without_agents`, which lists `claude`, `codex` and
`agy`; a new backend adds its program there). The pattern every fake follows:

- **Its arguments are parsed as the real parser does.** A variadic option takes
  values until the next argument that starts with a dash or `--`; everything
  after `--` is positional. An unknown option, too many positionals, or a file
  option naming a missing file fails with the CLI's own error and exit code,
  so a launch that composes argv wrongly fails its test rather than passing.
- **It loads what the real CLI loads** - settings, instruction files, MCP
  servers - from the same places and in the same order, so a test can assert
  what a session would actually have been given.
- **It writes one run log**, `<config dir>/fake-agent/<pid>.json`, in a shape
  every fake shares (`RunLog` in `common.mjs`): `backend`, `argv`, `cwd`,
  `settings` (each source in load order), `instructionFiles` (outermost
  first), `composedInstructions`, `openingPrompt`, `mcpServers`, `received`,
  `shell` and `exitCode`, then fields of the backend's own. A line a fake
  took from a paste it read with its submit key ends in that key, as a line
  break, and the host's second press submits it; a test compares a typed
  line through `common::typed::is_line`, never exactly, since a loaded
  runner makes that read on any send.
- **It exits once the test process that owns it is gone**: the one a
  `test-owner` file names in its config folder or a folder above it
  (`watchOwner` in `common.mjs`), which a world and a `TestDirs` write. It
  polls on an interval that keeps nothing alive. The owner is the test, never
  the fake's parent, and a file rather than a variable or an argument because
  the arguments are the CLI's and the host clears a session's environment. A
  long-lived child it starts does the same.
- **Its version is overridable**: `FAKE_AGENT_VERSION` changes what
  `--version` answers, so a tested-range check can be driven to either side.
- **It writes the artefacts the real CLI writes** that Floti reads: its
  live-session record, history and transcripts, in the real formats.

### Claude Code (`claude-code.mjs`)

Answers `--version` (2.1.999 unless `FAKE_AGENT_VERSION` says otherwise) and
`--help`, draws a prompt, echoes what is typed, and writes the session
registry record under `<config dir>/sessions/` (with a `<pid>.<hash>.key`
file beside it, as the real CLI keeps one, removed at exit), `history.jsonl`
and a transcript whose assistant rows carry a model and token usage.
`--resume` works only in the directory the conversation was recorded in. The
config dir is `CLAUDE_CONFIG_DIR`, or `~/.claude`.

- `--add-dir`, `--mcp-config` and `--allowedTools` are variadic, and
  `--plugin-dir` takes one path per flag; the opening prompt is the first
  positional. The tools `--allowedTools` allows are logged as `allowedTools`
  and the ones `--disallowedTools` denies as `disallowedTools`, each value read
  as the real CLI reads it: split on commas and spaces outside parentheses, so
  `Bash(git log:*)` is one rule.
- `--settings` takes a file or inline JSON; a missing file fails as the CLI
  does. User, project and local settings are loaded too, and logged in order.
- Hooks: the `hooks` of every settings source run as the real CLI runs them,
  through bash (Git Bash on Windows) with the event's JSON on standard input,
  at SessionStart, UserPromptSubmit, PreToolUse, PostToolUse,
  PermissionRequest and Stop. A PreToolUse answer of allow, ask or deny (or
  exit 2) decides the tool, the most restrictive of several winning; a deny
  rule of the settings or flags still refuses (a path rule read in Claude
  Code's forms: `//` absolute, `~/`, `/` and `./` from the working folder, a
  bare name in any folder below it), Plan refuses a write, and no answer
  leaves it to the mode, whose Plan lets a command run. Each run is logged in
  `hooks`, and `FLOTI_LAUNCH_DIR` as `launchDir`.
  `/act read|write|run|fetch <target>` calls Read, Write, Bash or WebFetch
  through all of it, logged in `actions` with the hook's answer, the outcome
  and whether it asked, and an ask waits as `/wait` does.
- Instructions: `<config dir>/CLAUDE.md`, then each folder from the root down
  to the working directory. In each, `CLAUDE.md` is loaded; `AGENTS.md` only
  where no `CLAUDE.md` was found in that folder or above it, unless settings
  set `instructionFiles` to `claude-md-and-agents-md`, when both load. Each
  file loads once. `--append-system-prompt-file` is logged as
  `composedInstructions`.
- Each `--mcp-config` value is inline JSON or a file; the servers are logged
  by name, and a missing file fails as the CLI does.
- `mcp add-json` and `mcp remove` write `.mcp.json` or `~/.claude.json` as the
  real CLI does.

At its prompt: `/exit` ends it with 0 and `/crash [code]` with the code given (3 when none; `/crash -1073741819` ends 0xC0000005 on Windows), `/wait` reports
"waiting" (a permission prompt) until `y` or `n`, `/busy <ms>` reports "busy"
for that long and `/busy hold` until `/idle` ends the turn (a test that must
see a turn begin, or end it when it means to, holds it: a busy period shorter
than the host's 750 ms read can pass unseen), `/child` starts a
long-running child process, `/serve <port>` starts a child serving HTTP on
127.0.0.1 at that port and answers `serving <port>` (a GET is answered with a
line naming it, as an HTML page, a POST with its body), `/flood <n>` writes `n` numbered lines
then `flood done`, `/links` asks for the mouse as the fullscreen CLI
does and prints a hyperlink and a bare address (logging the mouse reports it
is sent), `/shell <command>` runs the command in a shell with the session's own
environment and folder, as the real CLI's shell tool does (a test reads what a
program run from a session sees, such as `floti agent`), answers `shell <exit
code>` and logs the command, its output and its exit code in `shell`,
`/mcp <server> <tool> [json]` calls a tool of an MCP server it loaded, with a
progress token, and holds the session busy until it answers, `/bg <command>`
runs a command as a background command and takes its output as a new turn when
it finishes, and anything else is a prompt it records and answers. A tool call
still unanswered after `CLAUDE_CODE_MCP_AUTO_BACKGROUND_MS` (two minutes unless
the environment says) is moved to the background as the real CLI moves a long
MCP call: the session goes idle, and the result is taken as a new turn once it
arrives. `mcpCalls` (server, tool, arguments, whether it was moved, how many
progress notifications it was sent, the answer), `background` and `turns` log
what it did.

### Codex (`codex.mjs`)

Codex 0.174.0 as it was measured, for the contract suite's `codex` part and
`pnpm dev --drive`. It is installed as npm installs `@openai/codex`: the
package under a folder named like an npm prefix, with npm's own batch shim
(`codex.cmd`, its `node.exe` beside it) on Windows, which the host runs as
Node on the package's script, and an executable `bin/codex` elsewhere
(`FakeCodex::install(&dirs)` in the host's testkit; `writeFakeAgent(bin,
'codex')` in TypeScript). It refuses to start without `CODEX_HOME`, so no test
reaches the real `~/.codex`, and writes `$CODEX_HOME/fake-agent/<pid>.json`
in the shared run-log shape, with `conversation` (a UUID it picks), `config`
(each `-c` and what it read), `approval`, `sandbox`, `hooks`,
`hookFailures`, `hooksUntrusted`, `actions`, `mcpCalls`, `skills` and
`instructions` of its own, and a minimal rollout under `$CODEX_HOME/sessions`.

- `--version` says `codex-cli 0.174.0`, or what a `fake-version` file in
  `CODEX_HOME` names (`FakeCodex::report_version`), and never answers while a
  `fake-version-hang` file is there (`FakeCodex::hang_on_version`).
  `FakeCodex::update_in_place` rewrites the package's script and program at
  the same path, as `npm i -g @openai/codex` does. `login status` answers
  `Logged in using ChatGPT` on standard error, or `Not logged in` with exit 1
  while a `fake-signed-out` file is there (`FakeCodex::sign_out`).
  `debug models` prints the catalog 0.174.0 printed (two listed models and
  three hidden ones, each cut to a few fields), or a `fake-models.json` there
  (`FakeCodex::use_catalog`). While a `fake-models-hang` file is there it
  never answers and starts a process of its own that holds its output open,
  writing both pids to `fake-models-hang.pids` (`FakeCodex::hang_on_catalog`,
  `hung_pids`), for the tests that a Codex that does not answer holds up
  neither the host nor a launch past its bound. The contract's subject adds a listed model
  that lacks the upper levels, so the refusal of an effort a model lacks is
  driven. `-m` and `-c model_reasoning_effort` are logged as `model` and
  `effort`.
- A `floti` a test starts (`TestDirs::floti_command`) finds an install of
  it first on its `PATH`, with its own `CODEX_HOME`: a real `codex` can share
  its folder with Node, so it is put behind the fake rather than taken off
  `PATH`. A backend a test makes from a user environment finds Codex only on
  the `PATH` that environment names, and `TestDirs::user_env` names none.

- Every `-c` value is read as TOML, and as a plain string where it is not,
  as Codex reads it: a value a serializer did not write shows up there.
- Hooks given with `-c hooks.<Event>` run only with
  `--dangerously-bypass-hook-trust`, through Windows PowerShell on Windows
  and `sh -c` elsewhere, with Codex's event JSON on standard input. It reads
  their answers as Codex does: before a tool only a deny counts, and any
  other answer there is a failed hook it logs and goes ahead from; at a
  permission request an allow or a deny.
- `-a`, `-s`, `--approve-for-me` and
  `--dangerously-bypass-approvals-and-sandbox` set its sandbox and approval
  policy; `--approve-for-me` beside `-a` or `-s` is refused with exit 2, as
  Codex refuses it. A read or a command runs inside any sandbox, a write where the
  sandbox may write, and a fetch nowhere; what its sandbox does not run
  escalates: refused under `never`, approved by its reviewer under
  `--approve-for-me`, and otherwise its PermissionRequest hook runs and, with
  no answer, it asks at its own prompt.
- Its status is its own OSC 7501 reports, ended by ST: nothing at startup,
  `working`, `done` (then `idle` on the next key), `blocked` while it asks,
  `idle` when Escape interrupts a turn.
- It walks `AGENTS.md` and `.agents/skills` from its project root
  (`project_root_markers`, `.git` unset) to its folder, and logs its
  instructions as Codex orders them: the developer instructions, the skills
  it found, each `AGENTS.md`.
- Its input is bracketed paste submitted by CR; Escape stops a turn; its
  commands are the other agent's (`/busy`, `/idle`, `/wait`, `/act`, `/mcp`,
  `/shell`, `/report`, `/flood`, `/exit`, `/crash`), `/mcp` naming a server
  by its Floti name or its key.

### Antigravity (`antigravity.mjs`)

Antigravity's `agy` 1.6.0 as the re-proof measured it, for the contract
suite's `antigravity` part and `pnpm dev --drive`. The host's testkit runs it
as Node on its script (`FakeAntigravity::install(&dirs)`), and TypeScript
writes it as a batch file or shell script named `agy` (`writeFakeAgent(bin,
'antigravity')`). It refuses to start without `FLOTI_ANTIGRAVITY_STATE_DIR`,
the state root a test gives it in place of `~/.gemini/antigravity-cli`, so
no test reaches the real one, and writes `<state>/fake-agent/<pid>.json` in
the shared run-log shape. Its header in the script lists every behaviour; a
test reaches these through `FakeAntigravity`:

- `install` writes the record of a finished onboarding
  (`cache/onboarding.json`), as an agy a person has run once has;
  `forget_onboarding` takes it away, and the TUI then opens on the
  colour-scheme screen with no report until Enter, logged as
  `onboardingShown`.
- `login --status` answers signed in (exit 0, an `example.com` account),
  signed out (`sign_out`, exit 1) or offline (`go_offline`, exit 1, could not
  verify saved credentials), in 1.6.0's words.
- `models` lists 1.6.0's catalog, one `<model>-<effort>` id a line, or the
  ids `list_models` gives; offline it fails as agy does, and after
  `hang_on_catalog` it never answers and holds its output open with a process
  of its own (`hung_pids`), for the tests that a catalog agy never gives
  holds up nothing past its bound. `--model` and `--effort` are logged as
  `model` and `effort`, and an effort the model lacks is refused, exit 1.
- Each `--version`, `login --status` and `models` it is asked is a line of
  `fake-asks.log` (`asked`), so a test shows which questions a start or
  setup put.
- `--version` says `1.6.0`, or what `report_version` writes.



A second agent shaped unlike Claude Code, for tests that must not assume one
agent: a parent on one backend starting children on another, and an agent
whose rules and status come from `floti hook`, as a real agent with hooks runs
it. Its backend id is `other-agent`; the host's testkit runs it as
`OtherAgentBackend` (`OtherAgent::new(&dirs)`), and reads its run logs as
`OtherAgentRecord`. Its home is `OTHER_AGENT_HOME`, or `~/.other-agent`, and
it writes `<home>/fake-agent/<pid>.json` in the shared run-log shape, with
`conversation`, `resumed`, `title`, `model`, `launchDir`, `hooks`, `actions`,
`mcpCalls` and `answers` of its own.

- The opening prompt is the last positional argument, with no `--` before it
  (a prompt that starts with a dash needs one).
- Agent tools come from `--tools-config <file>`, a JSON `{ "servers": [{
  "name", "url", "bearer" }] }`: a list, with the token as `bearer`.
- Its rules and status come from `--hooks-config <file>`, a JSON `{ "command",
  "args" }` the host writes (`floti hook floti`). It runs that command at each
  point a real agent runs its hooks, with the event in Floti's own format on
  standard input and the environment it was started with (so the hook finds
  `FLOTI_LAUNCH_DIR`): `start` once it is up, `prompt` and `turn-end` around
  each turn, `blocked` while its own prompt waits on a person, and `tool` and
  `after-tool` around each of its own tools. Each run is logged in `hooks`
  with the answer, and its status is the hook's alone: it writes no status
  reports of its own while a hook runs, unless `--status-reports` asks it to.
  It has no permission flag of its own: the launch's mode and rules are in the
  launch folder's `rules.json`, which `floti hook` reads, so its adapter takes
  every rule Floti's grammar reads and every mode but Auto, and a child with no
  mode runs in Don't ask.
- `--model <name>` and `--instructions-file <file>` are how it takes an
  agent's model and body: it reads the file and logs its text as
  `instructions` (`OtherAgentRecord::instructions`). It takes skills as an
  index in the same file. It has no effort setting, so its adapter refuses an
  agent's effort for it, and the body is never typed to it.
- `--conversation <id>` names a new conversation and `--continue <id>` reopens
  one, in the folder it was recorded in.
- It declares MCP tools, and neither moves a long call to the background nor
  supports MCP tasks.
- `pnpm dev --drive` writes it as a program, `other-agent`, beside the Claude
  Code fake and chooses it in the dev database, so the window has two
  backends to pick from. The dev host is built with the `testkit` feature and
  offers it (`OtherAgentBackend::for_drive`) only where the window's
  environment names its home in `FLOTI_DRIVE_OTHER_AGENT`, which no session
  inherits. A release build has no `testkit` and cannot offer it.

At its prompt: `/exit` ends it with 0 and `/crash [code]` with the code given
(3 when none; `/crash -1073741819` ends 0xC0000005 on Windows); `/busy <ms>`
and `/busy hold` run a turn as Claude Code's fake does, until `/idle` for a
held one; `/wait` waits on its own permission prompt until `y` or `n`;
`/act read|write|run|fetch <target>` uses one of its own tools, asking its
hook first: it carries out what the hook allows (only a write changes
anything, the file it names; a read, run or fetch is recorded, and nothing
reaches the network), refuses what it denies, and asks at its own prompt (`y`
or `n`) when the hook asks or answers nothing, logging each in `actions` with
the hook's answer and what became of it (`ran`, `refused`, `allowed`,
`declined`); `/mcp <server> <tool> [json]` calls a tool of a server its tools
config named, after its hook, and logs the call and the answer in `mcpCalls`;
`/shell <command>` is the person's own shell escape, as Claude Code's `!` is,
and runs without asking; `/report <state> [text]` writes its program status
(OSC 7501: `working`, `idle`, `done` with a message, `blocked` with a kind
such as `question` or `auth`, or `error` with a message) and answers
`reported <state>`; `/flood <n>` writes `n` lines; anything else is a prompt
it records and answers. It exits once the test process that owns it is gone,
as every fake does.

A backend with the same fake and no MCP tools is `OtherAgentBackend::BARE_ID`
(`OtherAgent::backend_without_tools`): it is given no agent tools, whatever the
host would offer, so what it tells its parent is only its program's status,
from its OSC 7501 reports (its launch passes `--status-reports`).
`backend_that_cannot_start` names a program that is not installed, for a launch
that fails. `crates/host/tests/it/hearing.rs`
drives all of these: a child reports and a parent waits on its children, over
HTTP with the URL and token each session was given, and from a session's own
shell with the real `floti`.

A new backend gets its fake here, written to the same pattern, before its
backend code: the backend's tests drive the fake, never the real CLI.

## The backend contract

`crates/host/tests/it/contract` is the set of scenarios every full backend
passes, run once per backend with the backend as its one parameter. Each
drives a host whose one backend is the backend under test, on its fake, and
asserts in Floti's terms:

- **rules in each of the five modes**: in Plan, Ask, Accept edits, Don't ask
  and Bypass, a read and a write inside the session's folder, a command and a
  web fetch no rule names, and a command the agent's rules allow and one they
  deny, each carried out, refused or asked about as the mode and rules say;
  for an agent whose own modes stand for Floti's (Claude Code), the hook
  answers only the two the rules name and the agent's own mode decides the
  rest, which the scenario checks against what the hook proof record shows;
  the rules are in the launch folder before the agent starts, and its own
  launch folder is out of its reach even in Bypass;
- **status through a blocked prompt**: idle, working, waiting on a person with
  the conversation's id, and idle again, from the agent's own signals;
- **the conversation id and a resume**: the id is the session's from its
  launch, and a parent's resume of its ended child by name reopens that
  conversation in the folder it was recorded in (a resume from History also
  needs the backend's history source, which the other fake does not have);
- **each tool family called**: floti-sessions, floti-agents, floti-browser and
  floti-desktop (each answered by a window) and a plugin's tools, each under
  its own name with the session's token;
- **a child given a task and stopped**: the task is its first turn, it runs in
  the mode a child with nobody at its terminal runs in, a send arrives as one
  paste and the agent's own submit key, an interrupting send presses its stop
  key first, and a stop ends it;
- **a workspace's instructions and skills**: each instruction file once,
  outermost first, then the agent's body, then Floti's guide; each skill
  usable by name.
- **sessions messaging each other**: sessions started on their own, each in
  its own folder, send each other a message with `sessions_send`, two on the
  backend and each of them and one on Claude Code beside it, in both
  directions; each arrives as one turn under the line naming its sender.

What differs by backend is only how its fake shows what it was given and did:
its adapter in `contract/subjects.rs` implements `Subject`, reading the fake's
run log into one `Run`. A backend joins with its fake CLI, its adapter, and
one `contract_suite!(<module>, <adapter>)` line in `contract/mod.rs`; it
writes no scenario of its own. A scenario a backend cannot pass yet is skipped
for it by what its descriptor or hook binding says it has (a backend with no
hook binding skips the rules scenario), never by its name, and says so on
standard error.

One backend's part runs alone by naming it:

```
cargo nextest run -p floti-host --test it -E 'test(contract::other_agent::)'
```

and one scenario on every backend by naming the scenario, such as
`-E 'test(contract::) and test(/the_five_modes/)'`.

## The fake transports

A host on another computer is reached through the user's own `ssh` or a
command of their choosing, which `floti bridge` runs with `floti connect` as
its last argument. No test reaches another computer, runs a real `ssh`, or
reads or writes anything under `~/.ssh`, `sshd_config` or `authorized_keys`:
the fakes in `test/fake-ssh/`, run under Node, stand in for the transport and
run the line they are given on this computer, in the test's own folders. What
crosses them is carried unchanged, so the handshake and the protocol are the
real ones. They share `common.mjs`:

- **`floti` in the line is the binary the test built**, named by
  `FAKE_SSH_FLOTI`; any other program is looked up on `PATH`. The line is
  split into words as a shell does for a plain command (quotes group, nothing
  expands) and run without a shell, with this process's standard input,
  output and error, and its exit status is the fake's.
- **Each run is recorded** as one JSON line (`pid`, `program`, `argv`, `line`,
  and for ssh `options` and `target`) in the file `FAKE_SSH_LOG` names. A test
  reads it to assert how the transport was run. A run whose test process is
  gone (the `test-owner` file at or above that file's folder) ends, with the
  line's program.
- **`ssh.mjs`** takes ssh's own argv, `[-o <option>]... <target> <line>...`,
  joins the words after the target as ssh does, and refuses any other option
  as ssh does. `FAKE_SSH_FAIL` plays one of ssh's failures with ssh's own
  message and exit status 255: `denied` (`<target>: Permission denied
  (publickey,password).`), `unresolved` (`ssh: Could not resolve hostname
  <host>: Name or service not known`), `timeout`, `refused` and `noroute`
  (`ssh: connect to host <host> port 22: Connection timed out`, `Connection
  refused`, `No route to host`), `unknownkey` (a host key ssh has not seen:
  `No ED25519 host key is known for <host> ...`, then `Host key verification
  failed.`), `changedkey` (ssh's warning box, `Host key for <host> has
  changed ...`, then the same last line) and `password`, a host that wants a
  password: with `-o BatchMode=yes` it fails as `denied`; without, it writes
  ssh's prompt and waits on standard input, as a real ssh would, so a test can
  show a client never leaves it there. `FAKE_SSH_LOGIN_TEXT` plays a login
  whose shell start-up files print: that text goes to standard output before
  the line runs, where floti's connection would go.
- **`carry.mjs`** is any custom command that carries bytes: `[<argument>...]
  <line>`, the line to run as its last argument and every other argument only
  recorded.
- **They play a computer floti is installed on.** `FAKE_SSH_MISSING_LINE`
  plays one with no floti: a line starting with it fails as `sh` says a
  program it cannot find, with 127. `FAKE_SSH_FLOTI_VERSION` plays the floti
  there by its version line alone: `floti version` answers it, and nothing is
  run. The desktop's line for the OS and CPU
  (`SYSTEM_LINE` in `packages/core/src/hostInstall.ts`) answers
  `FAKE_SSH_SYSTEM` (`Linux aarch64`), or this computer's own as `uname -sm`
  or Windows' cmd says it. A line `<floti> setup` is always played, never run,
  because a real one registers the host to start at sign-in with this
  computer's scheduler: `FAKE_SSH_SETUP` is `running` (the default, status 0),
  `server` (a Linux server with lingering turned on: `The Floti host is
  running, and keeps running with nobody signed in.`, status 0),
  `next-sign-in` (status 10), `on-connect` (a WSL distro with no systemd:
  `The Floti host starts when a client connects.`, status 0) or
  `fail:<line>` (status 1), which plays a refused lingering too. The install
  scripts themselves run for real, with `HOME` and `LOCALAPPDATA` set to the
  test's own folder (`remote-install.scripts.test.ts`).
- **`wsl.mjs`** is `wsl.exe`, and no test runs the real one or touches a real
  distro. `wsl.exe` (or `wsl`) at the start of a line any fake runs is this
  file. It plays `--list --quiet` (the distros `FAKE_WSL_DISTROS` names,
  comma-separated; with none, wsl.exe's own "no installed distributions"
  text and a failure), `--version` (WSL 3.0.3.0), and `-d <distro> --
  <line>`, which runs the line in "the distro" (this computer, the test's own
  folders) as the fake ssh runs one, with `uname -sm` answering `Linux
  x86_64` unless `FAKE_SSH_SYSTEM` says otherwise, and the install line's
  `eval "$(echo <base64> | base64 -d)"` form decoded first. A distro it does
  not know fails with wsl.exe's own `There is no distribution with the
  supplied name.` and `Error code: Wsl/Service/WSL_E_DISTRO_NOT_FOUND`;
  `FAKE_WSL_NOT_INSTALLED` plays a PC with no WSL. What wsl.exe itself writes
  is UTF-16LE, or UTF-8 when `WSL_UTF8=1`, as the real one does; the fake ssh
  carries no `WSL_UTF8` across, as a real ssh does not. Runs are recorded
  with `program` `wsl` and the `distro`.

The host's tests (`crates/host/tests/it/remote.rs`) drive both through
`floti bridge`; the desktop's run the same files through its own bridge. A
headless server's host is the `floti host` executable as its user unit runs
it (no desktop, no SSH variables), which the test stops with its stop signal
as `systemctl --user stop` does, or kills and starts again as the unit's
`Restart=on-failure` does.

`floti setup` itself is tested against a fake OS (`crates/host/tests/it/setup.rs`)
that plays launchd and systemd's user manager in memory, Task Scheduler for
the logon task an earlier floti left on Windows, and,
for Linux, `systemctl get-default` (a desktop, a server, or a computer that
cannot tell) and lingering through `loginctl show-user` and `loginctl
enable-linger` (off, on, or refused). Nothing there registers anything with
this computer or turns lingering on for real. The same fake OS answers the
read-only looks `floti doctor` makes at the entry setup registered
(`systemctl --user is-enabled`; on Windows there is no entry, and doctor
looks at nothing), and setup's
Claude Code check runs the fake CLI installed as `claude` in the test's home.

`floti doctor`'s problems on this computer are tested in two places. The
checks themselves (`crates/host/src/this_computer`, `platform/user_path`)
are unit tests over a fake OS, a fake `claude` and a fake `PATH`, with each
OS's startup files and system lists written under the test's own root. The
program (`crates/host/tests/it/remote.rs`, and the desktop's
`doctor-hosts.floti.test.ts`) runs with its home in the test's folder, its
`PATH` set to one empty folder and the fake CLI as the only `claude`, in that
home's `~/.local/bin`; a test build of floti never
looks at this computer's sign-in entries or the user's `PATH` and says it
could not tell, so no test reads the real ones.

## Rules for every test

- **A failing test means something is broken**, in the app or in the test. Fix
  it or delete it. Tests are never retried.
- **Assert against an independent expectation**, not against the output of the
  code under test.
- **A test whose expected value comes from a fixture asserts the fixture is
  there first.** An empty expectation matches everything and passes with no
  evidence.
- A bug gets a failing test before its fix.
- **A test leaves nothing behind, by construction**: no temporary folder, no
  process, no read of the real home, whether it passes, fails or its process
  crashes. Cleanup never depends on the test reaching its own teardown, which a
  crash or a kill skips. Every folder a test makes is under its run's root,
  which the process that outlives the tests removes when the run ends, and
  every process it starts ends with it: a fake agent exits once the test
  process that owns it is gone. Nobody cleans up by hand after a test run. CI
  fails a run that leaves a test temp folder or a process behind, and
  `node scripts/test-leftovers.mjs <test command>` is the same check locally
  (see "Running them"); it is a tripwire for when that breaks, not a cleanup.

## Waiting

A test passes or fails the same way on a fast machine and a slow one. A sleep
followed by an assertion passes on the machine it was written on and fails on
a slower one, so no test has one.

- **A test waits on an event or a polled condition, never on time.** Every
  wait is bounded by the shared patience, and a wait that runs out fails
  naming what it waited for: the assertion it polled, or the message a Rust
  wait gives. The patience is 20 s in every tier, and each language has one
  constant for it: `PATIENCE` in `test/patience.ts` for TypeScript, passed as
  `vi.waitFor`'s `timeout`, set as Testing Library's default in
  `ui/src/test-setup.ts` and as Playwright's `expect` timeout in
  `e2e/playwright.config.ts`; and `PATIENCE` in the host's testkit
  (`testkit/client.rs`) for Rust, which no test shadows with a wait of its
  own. A passing test never comes near it.
- **No test waits out a real deadline, grace or interval.** When a duration is
  the behavior under test (a session ends within its grace, a handshake is cut
  at its deadline), the test steps time, as below; an integration test of the
  same path shows only that the event happens and what it leads to. Anything
  else measured against a bound waits on the event instead.
- **A test that says something did not happen proves it with a barrier.**
  After the action that must cause nothing, it causes a second, known event
  and waits for it; the first event to arrive must be that one. `files.test.ts`
  lets go of a watch, writes a file, watches again and writes another: the
  second file is told, and the first never was. Or it steps the logic, as
  below. Never "sleep, then assert nothing came", which proves only that
  nothing came yet.
- **Logic driven by timers or polling is tested by stepping it**: the test
  calls the step function with each state, or runs on fake timers
  (`vi.useFakeTimers`, then `vi.advanceTimersByTime` or
  `vi.runAllTimersAsync`), as `browser.test.ts` does for a page's retries. In
  Rust it runs on tokio's paused clock (`#[tokio::test(start_paused = true)]`,
  then `tokio::time::advance`), as the resources pass tests do, or calls the
  step itself. Integration tests check
  only the wiring: that the timer is set and reaches what it calls.
- **A module ported from TypeScript lists what Node or Electron did for it
  implicitly, and tests each.** Node's http server discards a request body
  nobody read; a file watch debounced an editor's write, truncate and write
  again. A port that does not do the same loses it without a sound, and
  only a test that names it notices.
- A sleep inside a fake that plays a slow program is fine, as long as no
  assertion depends on its length.

## Not covered by tests

Deliberately left out, because a test of them would be fragile or would test
something other than Floti:

- **Pixel geometry and computed styles** - gutters, radii, overflow at a window
  width, cursors and hover states, list bullets. The logic behind them (a CSS
  variable written, a setting applied, a write once per drag) is tested; what
  Chromium then paints is checked by looking: `pnpm dev --drive` and
  `drive-dev.mjs shot`.
- **Frame timing and performance budgets**, beyond the one search budget in
  `store/history.test.ts`.
- **What Chromium and Electron do on their own** - a hidden view still painting,
  cache bypass, zoom, the undo stack.

Compatibility with the real `claude` CLI changes with every CLI release, and
depends on what is installed on the machine, so it cannot be deterministic.
The diagnostic drivers cover it on demand: `pnpm claude-check` and
`pnpm fidelity` for the terminal, `pnpm agent-check codex|antigravity` for
the real Codex and Antigravity CLIs,
and `scripts/drive-dev.mjs` for looking at a running dev build. The `dev`
skill (`.claude/skills/dev`) describes them. None of them has to pass before
a change is done.

### Checking a real program

`pnpm agent-check <agent>` (`scripts/agent-check.mjs`, each agent's groups in
`scripts/agent-check/<agent>.mjs`) runs the program installed on this
machine, started as the host starts it (on Windows, Node on an npm package's
script; any other batch file through `cmd.exe`), and compares it with what
its backend and its fake assume. Run it by hand after the CLI updates and
before widening the backend's `TESTED_VERSIONS`; no test, suite or CI runs
it against a real CLI. It makes no model call and starts no session, keeps
its folders under one temp folder it removes, and bounds every question.
Whatever a question leaves running, the process tree it started included,
is ended once it answers or runs out of time, so it leaves no CLI process
behind; a last `processes` line says what it had to end. On macOS and Linux
a leftover whose parent was ended is re-parented, so it is found by the
process group the question ran in as well as by parent.
`pnpm codex-check` is `pnpm agent-check codex`.

Codex (`pnpm agent-check codex`) never reads Codex's config folder and prints
only the way `codex login status` says it is signed in.

| group | answers |
|---|---|
| `version` | `codex --version`, against the tested range and the fake's version |
| `help` | every flag Floti passes is in `codex --help`, and `codex resume` is there |
| `login` | `codex login status` gives a line the sign-in check reads |
| `models` | `codex debug models` has the fields the catalog reader takes |
| `config` | `-c developer_instructions` (quotes, a Windows path, Unicode) and `project_root_markers` reach `codex debug prompt-input` |
| `command-line` | the longest `developer_instructions` that arrives whole, by bisection, and the command line that took |

Antigravity (`pnpm agent-check antigravity`) prints of `agy login --status`
only whether it is signed in, never the account, and opens no credential.

| group | answers |
|---|---|
| `version` | `agy --version`, against the tested range and the fake's version |
| `help` | every flag, mode and effort Floti passes is in `agy --help`, and `login` takes `--status` |
| `login` | `agy login --status` gives an answer the sign-in check reads, and which |
| `models` | `agy models` lists ids the catalog reader takes, read as base models and levels, and how long it took |
| `config` | the state root is there, its onboarding record says setup is finished, and which keys a launch's settings set over the user's `settings.json` (names only) |

`--only=<group>[,<group>]` runs some, `--program=<path>` checks another
install (`--codex=<path>` too, for Codex), `--within=<ms>` bounds each
question in place of the agent's own bound, and `--out=<file>` writes the
results as JSON. Each line is `ok`, `differs` (a fixture or the tested range
to update) or `fails` (Floti's use of the agent would break); it exits 1
when a group fails. A `differs` is followed up by changing the fake
(`test/fake-agents/<agent>.mjs`) to match what the real CLI does, and a
`fails` by changing the backend. `src/main/agentcheck.test.ts` runs it only
against the fake agy.
