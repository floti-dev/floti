---
name: procedures
description: Fixed procedures in Floti - adding an app setting, changing the database schema, cutting a release, publishing the plugin SDK, and building the Windows installer. Use before doing any of those.
---

## Adding an app setting

`app_settings` is JSON per key, so there is no migration.

1. The key and its default in `AppSettings` / `DEFAULT_SETTINGS`
   (`core/src/types.ts`).
2. A validator in `SETTING_VALIDATORS` (`core/src/store/settings.ts`). The map
   is keyed by `keyof AppSettings`, so a key without one does not compile. Add
   its valid and invalid cases to the table in `store.test.ts`.
3. Its entry in the settings table (`core/src/settingsTable.ts`): label,
   description, section, the values it takes, scope (device or per host),
   what a session may do to it (change, only narrow, or nothing). A setting
   that governs what a host's sessions run or may do is a host setting: scope
   host, a field of `HostSettings` and `HostSettingsPatch` in
   `crates/floti-protocol` (then rewrite the generated files), its default and
   check in the host's `workspace/settings.rs`, and its key in
   `HOST_SETTING_KEYS` (`core/src/types.ts`), so the desktop reads and writes
   it on each host and never in `desktop.db`. A setting that decides what agents may
   reach or do, or what Floti or its sessions do on their own, is
   narrow-only. State the page does not show goes in
   `STATE_KEYS` instead. `settingsTable.test.ts` fails until one of the two
   holds the key, and when the values disagree with the validator.
4. Its row in the definitions of the page it is on
   (`ui/src/components/settings/<Page>.tsx`), its label and hint drawn from
   the table (`labelOf`, `hintOf`), with its test. The page and the search draw
   the same row from there.
5. Only if the value drives something outside the database: a branch in the
   `settings:write` handler in `main/ipc.ts`.

Reads are tolerant (unknown keys ignored, bad JSON falls back per key); writes
are strict (a malformed write throws and writes nothing). Internal state such
as `windowBounds` lives in the same table but is not a setting and has no row in
the pane.

## Changing the schema

Edit `core/src/store/schema.ts`, then run `pnpm db:generate`. The generated SQL
is embedded in the bundle, so skipping that step ships code that expects a
column its migrations never create. A new migration's tag is also appended to
`MIGRATIONS` in `crates/host/src/store/migrations.rs`, which the host embeds.

## Cutting a release

**A preview** is one command, with no commit and no CHANGELOG section:

    gh workflow run release.yml -f preview=true

It runs on `main` as it is. The run names the version `<base>-preview.<N>`:
`<base>` is `packages/desktop/package.json`'s version without its
pre-release part, or the next minor once that version is tagged, and `N` is
one more than the highest preview of `<base>` tagged. It writes that version
into `package.json` on its runners only, tags the commit, and publishes a
public pre-release, never `latest`, whose notes are the first-parent merges
since the last `v*` tag. It runs no `check` (main's own run did), signs in the
`release` environment as a stable release does, and leaves floti.dev alone.
It builds for Windows alone - the setup and portable exes and the two Windows
flotis the app carries - unless `-f platforms=all` asks for every platform.
`-f dry_run=true` does all of it but publish and tag, and runs on any branch
(`--ref <branch>`). Two dispatched previews never run at once, so they never
take the same number. GitHub keeps one waiting: a third dispatched while one
runs and one waits cancels the waiting one, so dispatch again if that was the
one you wanted. A preview runs no tests first, end-to-end or otherwise:
dispatch it as soon as it is asked for.

**A stable release** is a version bump merged to `main`:

1. Bump the version in `packages/desktop/package.json`. Merging that to `main`
   tags, builds and publishes. It must be greater, by semver, than every `v*`
   tag, or the release fails. A version with a pre-release part
   (`2.4.1-preview.12`) still publishes this way, as a public pre-release,
   never `latest`, but a preview is the command above.
2. Add a `## <version>` section to `CHANGELOG.md`. The release fails without
   one. Write it for someone deciding whether to download the exe: what changed
   for them, grouped by surface. No commit log, no test or tool names.

Run `pnpm check` and `pnpm test:e2e` locally first; CI does not run the
end-to-end tests. To see the whole release run first, push the branch to
`release-dry-run/<name>`: it builds, signs with a key made for the run and
checks everything, publishes nothing, and leaves the files and their
signatures as the run's `release-files` artifact (docs/PACKAGING.md, "A dry
run"). A real release is signed by the `sign` job with `MINISIGN_SECRET_KEY`
from the `release` environment, and fails there unless every signature
verifies against `crates/host/src/update/minisign.pub`. That environment is a
one-time prerequisite: the owner creates it with a deployment branch policy
admitting `main` alone, then sets the key as its secret, never as a
repository secret (docs/PACKAGING.md, "The release environment"). A stable
release then commits the install scripts and `update.json` to
floti-dev/floti-dev.github.io (floti.dev), after the release is published; a
preview does not. It needs a prerequisite the owner creates once,
`PAGES_DEPLOY_KEY` for the site, and its job fails naming it while it is
missing, to be re-run once it exists (docs/PACKAGING.md, "floti.dev"). A dry
run writes and checks floti.dev's files, runs the install scripts for real in
CI runners, and pushes nothing. Then merge and push. CI runs `pnpm check`
and the build on Windows, macOS and Linux - a failure on any of them blocks
the release - and verifies the exes, the dmg and zip, and the AppImage from
the inside before publishing. `packaging-check` and `verify:installer` are not part of a
release and run only when the owner asks. `verify:installer --yes` installs over
and then uninstalls the Floti desktop on this machine, leaving none behind.

## Publishing the plugin SDK

`@floti-dev/plugin-sdk` goes to npm on its own version, separate from
the app's.

1. Bump the version in `packages/plugin-sdk/package.json`: patch for a fix,
   minor for anything new (a manifest field, a bridge call, a hook), major
   only for a change that breaks a plugin that worked.
2. Run `pnpm check`. `test/package.test.ts` packs the SDK and uses it the way
   an author does, through `npm exec`, so a file missing from `files` fails
   there.
3. Merge to `main`. The `sdk` job in `release.yml` publishes when that version
   is not on npm yet, by trusted publishing, so no npm token exists anywhere.

The app and the SDK are independent: bumping one never publishes the other.
Floti desktop bundles the workspace SDK, so a validator change ships in the next app
release whether or not the SDK was bumped; bump it as well, or authors check
against an older validator than the Floti desktop they run.

## Building the Windows installer

`pnpm dist:win` goes through `scripts/dist-win.mjs`, never straight to
electron-builder: a stale standalone pnpm on PATH makes electron-builder fall
back to the npm collector and ship an exe with no `app.asar.unpacked`, which
dies on its first native module load. The wrapper checks the resolved pnpm.
`pnpm verify:artifact` checks a finished exe from the outside. Full process:
[docs/PACKAGING.md](../../../docs/PACKAGING.md).
