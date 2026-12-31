# Testing Floti

Floti has three test tiers plus on-demand diagnostic tools (which are not tests).

| tier | tests | with | how many |
|---|---|---|---|
| unit | one module's logic, in process | faked disk/processes/network/clock; in-memory DB | most tests, ms each |
| integration | real OS/process/socket/FS/DB boundaries | real processes & temp dirs; fake agents/transports (never real CLIs or SSH) | fewer, seconds each |
| end to end | main user workflows on happy paths through the built app | Playwright for Electron | very few: one per workflow |

**One tier proves a rule.** Put each test in the lowest tier that can prove it,
and do not duplicate edge-case assertions across unit, integration, contract,
and TypeScript suites. Integration tests prove wiring across real boundaries;
edge cases belong in unit tests.

## Scope, CI, and the test-scope hook

- **While building, run only the tests for what changed**, once each. A test
  that passed runs again only after the code it covers changes.
- **Tests that start a host, a session or an agent program run on GitHub**:
  `gh workflow run host.yml --ref <branch>` (`ci.yml` for the TypeScript ones).
  On a developer's machine run only the compile check and the unit tests of the
  change. The end-to-end run below is the exception.
- **Full suites belong to CI**: `pnpm check` (from `release.yml` -> `ci.yml`)
  and `host.yml` run on Windows, macOS, and Linux on every push to `main` and
  on pull requests. Other branch pushes run no workflow (`gh workflow run
  <ci|floti|host>.yml --ref <branch>` runs one by hand). Nobody runs `pnpm
  check`, `pnpm test`, or a whole crate locally unless the owner asks, and
  nobody waits on CI to merge.
- **Agent enforcement**: `.claude/settings.json` runs `scripts/test-scope.mjs`
  before every shell command and denies whole-suite runs (`pnpm check`,
  `pnpm test`, unfiltered vitest, `cargo nextest`/`cargo test` without a target
  binary, unfiltered `it_*` binaries, and any E2E run). When the owner asks for
  a suite, set `OWNER_ASKED_FULL_SUITE=1`.
- **End-to-end tests (`pnpm test:e2e`)** run locally only, and only before
  cutting a stable release (the `procedures` skill)—never for a preview, while
  building, or to finish a task. Anything only E2E caught is a lower-tier gap:
  add a failing unit or integration test, then fix it.
- **Repo-wide guards**:
  - `packages/desktop/test/old-name.test.ts` fails if any tracked file or path
    contains the deprecated pre-Floti name.
  - `crates/floti-protocol` tests fail if `crates/floti-protocol/generated/` is
    stale (`cargo run -p floti-protocol --bin generate`) or if `shared/ipc.ts`
    has an unclassified channel. Check generated TS with
    `pnpm exec tsc -p crates/floti-protocol/generated/tsconfig.json`.

## Running them

```bash
# TypeScript (Vitest)
pnpm vitest run <file>                                # one file, while building
pnpm vitest run --project ui <file>                   # projects: core, ui, desktop, sdk, sdk-svelte
pnpm test                                             # all vitest projects + coverage (CI / on request)
pnpm test:posix [file ...]                            # POSIX-specific tests (WSL on Windows, native elsewhere)
pnpm test:e2e                                         # builds app, runs all E2E specs (pre-release only)
pnpm --filter @floti/desktop exec node scripts/playwright.mjs test -c e2e <spec>  # one E2E spec

# Rust (cargo-nextest; .config/nextest.toml sets 60s slow warning, 5m timeout, 0 retries)
cargo check -p floti-host --all-targets               # compile errors without linking
cargo nextest run -p floti-host --lib -E 'test(<name>)'
cargo nextest run -p floti-host --test it_core -E 'test(<module>::)'
cargo nextest run -p floti-host --test it_agents -E 'test(<module>::)'
cargo nextest run -p floti-host --test it_plugins -E 'test(<module>::)'
cargo nextest run -p floti-host --test it_remote -E 'test(<module>::)'
cargo nextest run -p floti-protocol                   # protocol + ipc.ts catalogue + generated-file check
cargo nextest run --workspace                         # all crates (CI adds --profile ci)
cargo test --doc --workspace                          # doctests (nextest skips doctests)
cargo run -p floti-protocol --bin generate            # regenerate protocol schema & TS

# The phone app, in packages/mobile (a pnpm workspace of its own)
pnpm vitest run src/runtime/<file>                    # its runtime, on a stepped clock; no phone
pnpm typecheck                                        # reads the core's bindings: `pnpm core:android` first
./gradlew :floti-push:testDebugUnitTest               # in android/ after `pnpm prebuild`: what the notifications' Kotlin decides, on the JVM
./gradlew :floti-terminal:testDebugUnitTest           # there too: where the terminal's view stands, and its box drawing

# The push relay, in packages/relay (a pnpm workspace of its own)
pnpm vitest run test/<file>                           # in the Workers runtime, with stand-ins for Google and Apple

# Speed budgets & leftover check
pnpm test:speed                                       # TS then Rust speed budgets (local, on request only)
node scripts/test-leftovers.mjs <test command>        # fails if run left temp dirs or processes behind
```

`crates/host/tests/` splits integration tests into four binaries so edits only
relink the affected slice:

- `it_core` — host lifecycle, sessions, keeper, workspace browsing, settings, profiles, templates, files, history, OS invariants
- `it_agents` — agent backends, hooks, agent tools, fake agents, and `contract/`
- `it_plugins` — plugin registry, runtime (V8/`deno_core`), background, exec, fetch, pages, secrets, services, host plugin tools
- `it_remote` — remote host, bridge, WSL, setup, install, uninstall, self-update

A filter without `--lib` or `--test <bin>` builds and links every test binary
in the crate first.

## Coverage and speed budgets

- **Coverage**: `pnpm test` measures `packages/*/src` (excluding diagnostic
  drivers and spike page) and writes HTML to `reports/coverage`. Thresholds in
  `vitest.config.ts` are a fixed floor of **70%** (branches **68%**). Targeted
  `pnpm vitest run <file>` skips coverage.
- **Speed budgets**: never run in `pnpm test`, `pnpm check`, or CI. TS budgets
  are `*.speed.test.ts` (excluded from `vitest.config.ts`, run one-at-a-time by
  `vitest.speed.config.ts`). Rust budgets live in `::speed::` unit modules
  marked `#[ignore]` and run via `cargo nextest run --workspace --lib
  --run-ignored only -E 'test(/::speed::/)'`. `pnpm test:speed` runs both
  locally on request at the end of an effort.

## Cross-OS and WSL

- Every test runs on Windows, macOS, and Linux. OS-only tests use
  `it.runIf(process.platform === ...)` with a comment stating why.
- Use `linkFolder` (`test/links.ts` / `testkit::link_folder`) for junctions on
  Windows and symlinks on POSIX. Use `shortPath` (`test/links.ts`) when testing
  Windows 8.3 `TEMP` aliases (`RUNNER~1`), and remember macOS `/var` links to
  `/private/var`: resolve both paths before containment checks.
- `pnpm test:posix` (`scripts/test-posix.mjs`) runs OS-differing tests natively
  on macOS/Linux and inside WSL on Windows (mirroring the tree via `rsync` to
  `~/.cache/floti-posix/<checkout>` with Node 22+ and Linux `node_modules`).
- **Vitest projects** (`vitest.config.ts`): `core` (Node), `ui` (jsdom +
  Testing Library, query by role/accessible name), `desktop` (Node with
  `vi.mock('electron')` or real hidden Electron via `test/electron-fixture.ts`
  for Chromium-only behavior), `sdk` (Node + jsdom), `sdk-svelte` (jsdom).
  Test-only helpers under `src/` use `*.testkit.ts(x)` so coverage skips them.
  On Linux without a display, Electron fixtures spawn a private Xvfb; Ubuntu
  23.10+ requires `chrome-sandbox` owned by root with mode `4755`.
- **jsdom traps**: `user-event` hangs under fake timers (use `fireEvent`);
  jsdom lacks `ResizeObserver`, `scrollTo`, and `execCommand` (stub as in
  `CodeEditor.testkit.ts`).

## Isolation, cleanup, and test harnesses

- **Cleanup by construction**: never rely on teardown running after a crash or
  kill. Every Vitest (`test/run-root.ts`) and Playwright (`e2e/run-root.ts`)
  run points `TMPDIR`/`TEMP`/`TMP` at a per-run `floti-test-*` root removed by
  the outliving runner. Every Rust host test uses `TestDirs` (paths with
  spaces, declared last in structs so it drops last, failing if open handles
  remain) and writes a `test-owner` PID file so every fake exits if the test
  process dies. `RunningHost::stop().await` (and its `Drop` unwind) ends
  sessions and releases the store; executable-kill tests verify
  `process_tree::descendants` all exited.
- **`scripts/test-leftovers.mjs`** checks for leftover test temp dirs and
  orphan processes (`floti*`, Node, shells, `conhost`, Electron, Xvfb) spawned
  during a run. CI runs `before <file>` / `after <file>` around both TS and
  Rust suites. It only reports—it never kills or deletes.
- **No external state**: tests never touch real `~/.claude`, real agent CLIs
  (`TestDirs::floti_command` strips agent binaries from `PATH`), real `~/.ssh`,
  the user's credential store (`TestDirs` marks folders for key-file secret
  sealing; `without_secret_store` tests absence), or the system clipboard
  (`FLOTI_RUN_CLIPBOARD` in E2E).

Key harness locations (internals and flags are documented in code comments):

- `crates/host/src/testkit.rs` — `TestDirs`, `RunningHost`, `TestClient`,
  `GitRepo`, `link_folder`, and Rust test binaries (`floti-fake-agent`,
  `floti-fake-gui`, `floti-fake-program`).
- `test/fake-agents/` — one strict fake CLI per backend sharing `common.mjs`,
  writing `<config dir>/fake-agent/<pid>.json`. Add a backend's fake before its
  backend implementation.
- `crates/host/tests/it/contract/` — parameterized contract suite run once per
  backend (`contract_suite!` in `contract/mod.rs`, adapters in
  `contract/subjects.rs`). Run one backend with
  `--test it_agents -E 'test(contract::<backend>::)'` or one scenario across
  backends with `-E 'test(contract::) and test(/<scenario>/)'`.
- `test/fake-ssh/` — fake `ssh.mjs`, `carry.mjs`, and `wsl.mjs` sharing
  `common.mjs` for remote/WSL tests without touching `~/.ssh` or real distros.
- `test/fake-tailscale/` — a fake `tailscale.mjs`, given in `HostRun::tailscale`.
  A test host is given none, so no test reaches the real one.
- `packages/desktop/test/` — desktop test helpers (`world.ts`, `electron.ts`,
  `browser-electron.ts`, `electron-fixture.ts`, `hosted.ts`,
  `history-fixture.ts`, `overlay-world.ts`, `mcp-client.ts`, `self-signed.ts`).
- `packages/desktop/e2e/` — happy-path workflow specs and `e2e/desktop.ts`
  fixture (`world`, `desktop`, `relaunch`). Its helpers find and open a session,
  a panel, a page, a capsule and a group by role and accessible name; a spec uses
  those rather than markup of its own. What has no role or name is read from a
  `data-*` marker, and a terminal's text from `window.__flotiTerminals()`.

## Rules for every test

- **A failing test means something is broken**—fix it or delete it. Never retry
  tests.
- **Assert against an independent expectation**, not output derived by the code
  under test. If expected values come from a fixture, assert the fixture is
  non-empty first.
- **Every bug gets a failing test before its fix.**
- **Waiting and timers**:
  - Wait on events or polled conditions bounded by `PATIENCE` (20 s:
    `test/patience.ts` in TS, `testkit/client.rs` in Rust), never on sleeps.
  - Never wait out real deadlines, graces, or intervals: step time with
    `vi.useFakeTimers` / `vi.advanceTimersByTime` (TS) or
    `#[tokio::test(start_paused = true)]` / `tokio::time::advance` (Rust).
  - Prove something did *not* happen with a **barrier** (trigger a second known
    event and assert it arrives first), never sleep-then-assert.
  - When porting a module from TS to Rust, list and test what Node/Electron
    previously did implicitly (e.g., draining unread HTTP bodies, file-watch
    debouncing).
  - Sleeps inside a fake playing a slow program are fine as long as no
    assertion depends on the duration.
- **Not covered by tests**: pixel geometry/computed styles (verify visually
  with `pnpm dev --drive` and `drive-dev.mjs shot`), frame timing, and
  Chromium/Electron internals.

## Diagnostic tools and `agent-check`

Real CLI compatibility is non-deterministic and checked on demand—never in
tests or CI (see `.claude/skills/dev`):

- `pnpm claude-check`, `pnpm fidelity`, `scripts/drive-dev.mjs` — terminal and
  UI diagnostics; no change owes a driver run.
- `pnpm agent-check <codex|antigravity>` (`pnpm codex-check` aliases `codex`,
  implemented in `scripts/agent-check.mjs` and `scripts/agent-check/<agent>.mjs`)
  — compares the locally installed CLI against backend and fake assumptions
  without making model calls, opening credentials, or leaving processes behind.
  Run after a CLI upgrade and before widening `TESTED_VERSIONS`. Flags:
  `--only=<groups>`, `--program=<path>` (`--codex=<path>`), `--within=<ms>`,
  `--out=<file>`. Statuses: `ok`, `differs` (update fake/range), `fails`
  (update backend; exits 1). `src/main/agentcheck.test.ts` tests it against the
  fake CLI only.
