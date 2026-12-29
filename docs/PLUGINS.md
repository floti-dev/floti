# Plugins

The host runs them (`crates/host/src/plugins`): their registry, settings,
secrets, programs, services, backgrounds, tools and their pages' `fetch`.
Main keeps the `floti-plugin://` scheme (`main/plugins/protocol.ts`); the
window draws their pages. `packages/plugin-sdk` holds the manifest validator
Floti loads with, so a manifest change starts there. `apiVersion` is 2; any
other is refused with an error in Settings naming version 2 as the only one,
never a crash.

Writing a plugin is in
[packages/plugin-sdk/README.md](../packages/plugin-sdk/README.md). This is how
Floti runs one. A plugin's agent tools are served by the host's listener, in
[AGENT-TOOLS.md](AGENT-TOOLS.md#plugin-tools).

## API version

- Version 2 is the only one. Its pages are served on `floti-plugin://<id>/`
  and get `window.floti`; its background is an ES module the host runs in an
  isolate of its own (`crates/host/src/plugins/runtime`), with `floti`,
  `BroadcastChannel` and timers and nothing else, importing only its
  plugin's own files by relative path. What needs a window (opening a page or
  a link, asking for a secret, starting or listing sessions) rejects there.
  `examples/sample-plugin` is one.

## The SDK

The SDK is published to npm as `@floti-dev/plugin-sdk`, and authors
start with `npx @floti-dev/plugin-sdk create`. It ships what `files` in
its `package.json` lists, and nothing it ships may reach outside its own
folder: run through npx, that folder is a cache.

## Pages

- A plugin page is served on `floti-plugin://`, one origin per plugin,
  framed out of process, with no preload and no Node. The bridge and the
  primitives stylesheet are injected into every page it serves. The same
  plugin on a remote host has an origin of its own,
  `floti-plugin://<id>.<label>/` (`shared/plugins/origin.ts`), served from
  that host's files only, so no storage or navigation is shared between
  hosts; This PC's stays `floti-plugin://<id>/`.
- Its CSP has `connect-src 'none'`: `floti.fetch` (the host's `plugins/net`)
  is its only way out, to origins the manifest lists and to its own service
  (`service:/path`), checked again on every redirect hop. A background's
  `floti.fetch` is held to the same rule.
- `guards.ts`: `will-frame-navigate` keeps a plugin frame on its own origin,
  and plugin origins get `clipboard-sanitized-write` and no other permission.
- The host answers a page's calls, `BroadcastChannel` posts included. The
  window asks it over its own connection (`app/host/plugins.ts`), and draws
  or answers what concerns only its own pages: opening a page and a link
  (`shared/plugins/client-calls.ts`), the theme. A remote host's pages call
  that host only, over its own connection (`bridgeFor(host)`).
- Frames live outside React (`app/pluginFrames.ts`) and move between slots
  with `moveBefore` (`ui/src/lib/frameParking.ts`); `appendChild` would reload
  them. One relay
  (`renderer/src/plugins/relay.ts`) per page owns every frame's port.
- An entry of the manifest's `panels` or `tabs` that says `mobile` is one a
  phone lists; the host passes it on in `plugins:list`. A client that keeps pages keeps them for the
  plugin's `contentHash`, which outlives the host and moves when a read of the
  folder finds a page file changed; `plugins:files` names those files
  (`plugins/page_files.rs`).
- A phone sets `data-touch` on a page's `<html>`, and `floti.css` sizes the
  primitives for a finger under it.
- A plugin's failure shows in its own surface (`PluginFrame`), never in Floti's
  chrome, and never takes Floti down.
- The pages of a plugin with `pageStrip` are tabs of one panel, as any tabs but
  apart from what its session reads. A page's frame ends once no arrangement holds it, whatever removed it
  (`useHeldFrames.ts`).

## Background

- A background module has no frame and no storage of its own; the host
  relays its `BroadcastChannel` posts to and from the plugin's pages on every
  client.

## Programs and services

- `floti.exec` runs only programs the manifest names, with an argument array
  and no shell. A service gets a loopback port and a token for the run. Both
  run with the user's rights, which is why Settings names them. Turning a
  plugin off or reloading it ends its calls in flight, programs and service.

## Tools

- A plugin's tools (`agent` in its manifest) are served by the host as one
  more family on its agent tools listener, answered by its background module
  (`floti.tools.handle`) in the host's isolate, with no client attached. A
  plugin sends no notifications and
  never sends a running session anything: a session calls it, not the other
  way round.
- A tool call may leave a link to one of the plugin's tabs in the session that
  made it (`call.link`; `server/features/links.rs`). The host knows the session
  from the call, so a plugin names none, and a page has no way to leave one.
  `floti.links.update` and `floti.links.remove` reach the plugin's own links
  alone, in every session that has one, and answer the same where none has. A
  tab the manifest lacks is refused, and one it no longer has is in no list. The
  title, note and words of a link are drawn as text. Nothing of a link is logged.
- A tool its manifest marks `readOnly` is listed with `readOnlyHint` and
  passed as `--allowedTools mcp__floti-plugin-<id>__<tool>` to the sessions
  Floti starts, fixed at launch; Settings marks it. Every other tool asks, and
  a deny rule of the user's still wins.

## Sessions and links

- A plugin whose `sessions` lists `start` may ask to start one (`sessions.start`): only from
  a click in its page (the relay checks the window's user activation), and
  only once the user agrees in Floti's dialog, which shows the program it
  runs on (the host's default where installed), folder, name, first message
  and command. The host composes the launch from what it
  checked and holds; the window answers
  yes or no, on the connection it was asked on, and never says what to run.
- A plugin whose `sessions` lists `list` sees Floti's sessions since it opened
  (`sessions.list`, the `sessions` event), shaped by the host
  (`server/features/plugins/sessions.rs`), whose shape has no field for
  anything of a conversation: no argv, conversation id or `waitingFor`. A
  session's id there is the one its tool calls carry, minted by the host,
  never its row id.
- Any plugin may open an `https` link in the browser (`open`), from a
  click only (the same relay check), one a second. The page that draws it
  checks it is an `https` address (`client-calls.ts`); the window opens it through `browser:open`, so it meets
  the reach rule a typed address does. The plugin never reads or drives it.

## Development

- `FLOTI_PLUGINS` registers folders in a dev build only.
