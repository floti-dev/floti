# Writing a Floti plugin

`@floti-dev/plugin-sdk` holds the types, the manifest validator and schema,
helpers for any framework and the `floti-plugin` command for building Floti plugins. The runtime
itself - the bridge (`window.floti`), the theme and the primitives stylesheet - comes from the Floti that runs the
plugin, so a plugin never ships a copy of it.

## What a plugin is

A plugin is a folder on your computer with a `floti-plugin.json` at its root.
You register the folder in Floti, and Floti reads the manifest and serves the
folder to its pages.

- Every page the plugin has is an ordinary HTML page, served at
  `floti-plugin://<id>/<path>`. That origin is the plugin's identity: its
  storage, its messages and its permissions are its own, and no other plugin
  or Floti page shares them.
- Its pages run in a process of their own, separate from the desktop's window. A
  plugin that loops forever or crashes takes down its own pages and nothing
  else.
- A page has no network access and no access to the computer. It asks Floti,
  through `window.floti`, for what the manifest says it may have: requests to
  the hosts it lists, the programs it names, the secrets it declares.
- Its background, the code that runs with no page open, is a module the host
  runs in an isolate of its own. See [Background](#background).

## API versions

`apiVersion` in the manifest says which plugin API the plugin was written
against. Floti runs version 2, and `floti-plugin create` writes it: a page's
bridge is `window.floti`, on the page's `floti-plugin://<id>/` origin, and
`background` is a `.js` or `.mjs` module the host runs in an isolate. A
manifest with any other `apiVersion` is refused, and Settings says that
Floti runs only version 2.

## What breaks in 2.0.0

2.0.0 is for Floti 3.0 and later, and gives every name the plugin surface has
to Floti. A plugin built against 1.x changes these, all at once, and runs
`npm run validate` after:

- **The manifest file** is `floti-plugin.json`. A folder that holds only the
  old file has no manifest, and Floti refuses it as it refuses any folder
  without one. The schema is `floti-plugin.schema.json`, so the manifest's
  `$schema` is `./node_modules/@floti-dev/plugin-sdk/floti-plugin.schema.json`.
- **The command** is `floti-plugin`: `floti-plugin validate` in the plugin's
  `validate` script.
- **The page's CSS**: the stylesheet is `/__floti/floti.css`, in the layer
  `floti` (declared as `theme, base, floti, components, utilities`), the
  primitives are `floti-button`, `floti-row` and the rest, and the theme's
  variables are `--floti-<token>`, `--floti-radius` and `--floti-hue-<name>`.
  The reserved path a plugin's files may not use is `__floti/`.
- **The service** is given `FLOTI_SERVICE_PORT`, `FLOTI_SERVICE_TOKEN` and
  `FLOTI_PLUGIN_ID`, and Floti's requests carry the token as the
  `Floti-Service-Token` header.
- **The exports** are `FlotiContext`, `FlotiTheme`, `FlotiEvents`,
  `FlotiStore`, `FlotiError` and `FlotiErrorCode`, and the React and Vue hooks
  are `useFlotiEvent`, `useFlotiTheme`, `useFlotiVisible` and
  `useFlotiSettings`. A failed call rejects with an error named `FlotiError`.
- **apiVersion 1 is gone**: the validator accepts version 2 only.

The tool server (`floti-plugin-<id>`), settings and secrets stay as they are.

## Quick start

```
npx @floti-dev/plugin-sdk create my-plugin
```

writes a working plugin into `my-plugin/`: a rail icon, a sidebar
panel, a page and a background module that counts the pages the panel opens on
the rail icon, in plain HTML and JavaScript with nothing to build. Then, in
Floti:

1. Open Settings > Plugins and press **Add folder**.
2. Pick `my-plugin`. Its icon appears on the rail.
3. Edit `pages/panel.html`, `pages/panel.js` or `background/main.js` and save. Floti
   reloads the plugin.

The new plugin's `package.json` has this SDK as a development dependency.
`npm install` puts it in the plugin's `node_modules`, where the manifest's
`$schema` points, and `npm run validate` then runs `floti-plugin validate`. It
checks a plugin the way Floti does when it loads it - the manifest, then every
file the manifest names - and exits 1 when Floti would refuse it:

```
cd my-plugin
npm install
npm run validate
```

Floti needs none of this to run the plugin; it is for your editor and for
checking. To add the SDK to a plugin you already have:

```
npm install --save-dev @floti-dev/plugin-sdk
```

Keep it current (`npm update @floti-dev/plugin-sdk`) so `validate`
agrees with the Floti you run.

### Reloading

Floti watches the manifest and the folders the pages named in it live in, and
reloads the plugin a moment after a burst of writes ends. A build that writes
to `dist/` reloads it once. Keep pages in a folder (`pages/`, `dist/`) rather
than at the plugin root: a page at the root is watched as a single file, so a
script beside it would not trigger a reload. `node_modules` is never watched.

Settings > Plugins > the plugin > **Reload** reads the folder again by hand.

## The manifest

`floti-plugin.json`. Every surface is optional; a plugin with none loads and
does nothing. For editor completion, `$schema` points at the SDK's schema in
the plugin's `node_modules`, as `floti-plugin create` writes it:

```json
{ "$schema": "./node_modules/@floti-dev/plugin-sdk/floti-plugin.schema.json" }
```

Paths (`icon`, every `entry`, `background`, `service.node`) are relative to the
plugin folder and may not leave it, through `..` or a link. Nothing may live
under `__floti/`, where Floti serves its runtime.

| field | what it is |
| --- | --- |
| `apiVersion` | Required. `2`. See [API versions](#api-versions). A Floti that does not speak it refuses the plugin and says so in Settings. |
| `id` | Required. 1-63 lower-case letters, digits and dashes, starting with a letter or digit. The plugin's origin is `floti-plugin://<id>`. Two loaded plugins cannot share an id. |
| `name` | Required. What Floti calls the plugin, up to 60 characters. |
| `version`, `description` | Shown in Settings. Up to 40 and 300 characters. |
| `icon` | An `.svg` or `.png`, 64 KB at most. Drawn as a mask, so only its shape counts: it takes the rail's own colours. |
| `rail` | `{ "title", "panel" }`: a rail button with that tooltip, opening that panel in the sidebar. |
| `panels` | Sidebar panels by name: `{ "title", "entry", "actions"?, "mobile"? }`. |
| `tabs` | Pages that open as panels, by name: `{ "title", "entry", "mobile"? }`. `"mobile": true` on either says that page works on a phone. See [On a phone](#on-a-phone). |
| `pageStrip` | `true` keeps the pages in `tabs` together, as the tabs of one panel. See [Tabs](#tabs). |
| `background` | Code that runs whenever the plugin is on: a `.js` or `.mjs` module. See [Background](#background). |
| `commands` | Entries in the command palette: `{ "id", "title", "tab"? }`. |
| `settings` | A settings page Floti draws: see [Settings](#settings). |
| `network` | The origins `floti.fetch` may reach. |
| `secrets` | The secret keys the plugin uses as `{{key}}`. |
| `exec` | Programs `floti.exec` may run, by name. |
| `service` | One long-running process Floti supervises. |
| `agent` | Tools sessions can call, answered by the background. See [Tools for sessions](#tools-for-sessions). |
| `sessions` | What the plugin may do with the sessions Floti hosts: `"start"` lets its pages ask to start one ([Starting a session](#starting-a-session)), `"list"` lets them see them ([Seeing sessions](#seeing-sessions)). |

Names - panel and tab keys, action, command and program names - are 1-32
lower-case letters, digits and dashes.

Limits: 20 panels, 50 tabs, 5 actions a panel, 100 commands, 100 settings, 50
origins, 50 secrets, 50 programs, 64 arguments and 64 environment variables a
program, 50 tools.

Floti warns about a top-level field it does not know, and loads the plugin
anyway. Everything else it refuses, and lists every problem at once:

```
floti-plugin.json: rail.panel must name one of the panels - "main" is not one
```

## Surfaces

### Rail and panels

A `rail` entry puts a button on Floti's rail. Pressing it opens its panel in the
sidebar; pressing it again puts the sidebar away. The user can hide the button
from the rail's right-click menu like any of Floti's own.

Floti draws the panel's header: its `title`, and an icon button for each of
its `actions`. A press arrives at the panel as the `action` event:

```json
"panels": {
  "main": {
    "title": "Runs",
    "entry": "dist/panels/main.html",
    "actions": [
      { "id": "refresh", "title": "Refresh", "icon": "refresh" },
      { "id": "new", "title": "New run", "icon": "plus" }
    ]
  }
}
```

```js
floti.on('action', ({ id }) => {
  if (id === 'refresh') reload()
})
```

The icons are Floti's: `refresh`, `plus`, `search`, `list`, `settings`,
`external`, `pin`, `edit`, `trash`, `link`, `eye`.

### Tabs

Each entry of `tabs` is a page that opens as a panel, beside the session on
show. It moves and fills the window like Floti's own panels, keeps its state
while it does, and is reopened when Floti starts again. Put in a window of its
own, or back, it loads once more.

A plugin opens these pages itself:

```js
await floti.tabs.open('run', { id: 42 }, { title: 'Run 42' })
```

The parameters are part of the page's identity: the same page with the same
parameters is brought forward, and other parameters open another panel. They are
up to 16 keys of strings, numbers and booleans (a string up to 512 characters),
and the page reads them from `floti.context.params`. `title` names the panel until its page names it:

```js
floti.surface.setTitle('Run 42 - passed') // null puts back the manifest's title
```

A plugin that opens many tabs - a list, then an item, then another - can keep
them in one place with `"pageStrip": true`. Its pages are then the tabs of one
panel of its own. `floti.tabs.open` opens a page
there, or brings forward the page with the same parameters; `setTitle` names
its tab. A tab closes by its cross, or with Ctrl+W (Cmd+W on macOS), and closing
the last one closes the panel. Without it, the pages open among what the session
reads.

A list that opens an item on a click can open it as a preview, the way a click
on a file in Floti does: the next page opened as a preview takes its place, so
clicking down a list does not leave a panel per item. It stays once the user
presses **Keep** in its header, opens it with Ctrl+click (Cmd+click on macOS), or
when it is opened to stay:

```js
row.onclick = () => floti.tabs.open('run', { id }, { preview: true })
row.ondblclick = () => floti.tabs.open('run', { id }) // opened to stay
```

A page the user has started changing should stay too, as a file being edited
does. It says so itself:

```js
input.oninput = () => floti.surface.keep()
```

With `pageStrip`, the preview is one of the plugin's pages and replaces only
another of its pages. Without it, a page shares the session's one preview with
Floti's files.

### On a phone

Floti on a phone draws a plugin's pages too, the ones the manifest marks:

```json
"panels": { "main": { "title": "Runs", "entry": "dist/panels/main.html", "mobile": true } },
"tabs": { "run": { "title": "Run", "entry": "dist/tabs/run.html", "mobile": true } }
```

`mobile` is `false` when it is left out, and goes on an entry of `panels` or `tabs` only. Mark
each page the marked ones open: one without it does not open on a phone.
Floti 3.5.0 is the first that reads it. An older one ignores it and loads the
plugin all the same.

A phone keeps a plugin's pages to open them offline. It does not when the files
beside them are more than 2,000, in more than 2,000 folders or over 64 MB
together: the pages still work while it is connected, and the plugin's log says
why they are not kept.

A page finds out that it is on a phone from `data-touch` on `<html>`, which is
there from its first script and never changes:

```css
:root[data-touch] .toolbar { flex-wrap: wrap; }
```

```js
const onPhone = document.documentElement.hasAttribute('data-touch')
```

`floti.onHostComputer` is a different question, and is `false` on a phone: what
opens a window or reveals a file on the plugin's computer has nobody looking at
it there. See [Where a page runs](#where-a-page-runs).

With `data-touch`, Floti's primitives are sized for a finger: what is pressed is
at least 48px high, fields have 16px text, and a `floti-bar` wraps. The
variables a page's own controls can follow are `--floti-control` (a control's
height), `--floti-line` and `--floti-row-min` (a row's), and `--floti-text-body`,
`--floti-text-control`, `--floti-text-field` and `--floti-text-small`. `<body>`
keeps clear of what the screen's corners and system bars cover; a page that
fixes something to an edge adds `--floti-safe-top`, `--floti-safe-right`,
`--floti-safe-bottom` or `--floti-safe-left` to it.

A `padding` of your own on `body` replaces the one that keeps it clear. Pad an
element inside `body` instead, or add the safe area to yours:

```css
body {
  padding-top: calc(12px + var(--floti-safe-top, env(safe-area-inset-top, 0px)));
  padding-bottom: calc(12px + var(--floti-safe-bottom, env(safe-area-inset-bottom, 0px)));
}
```

The left and the right are the same. The variables come with Floti's
stylesheet, and `env()` stands in on a page without it.

What differs there:

- **A page of `tabs` is pushed over the last one.** Nothing stands side by side and
  there are no previews: `floti.tabs.open` shows the page, and Back returns.
- **Nothing hovers.** A control shown on hover is invisible and can still be
  tapped, so show it always, or leave it out. Put hover styles under
  `@media (hover: hover)`, and never say something only in a tooltip.
- **There is no dragging with HTML drag and drop**, and no keyboard shortcuts.
  Give each a control that does the same.
- **Every call is a round trip**, often over a mobile network. Load once and
  filter in the page.
- **The width starts at 360px.** Give the page a viewport, or it is laid out as
  wide as a desktop's and shrunk:

  ```html
  <meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover" />
  ```

  Let bars wrap, give a grid's columns `minmax(0, 1fr)`, and wrap long values
  with `overflow-wrap: anywhere`.

To try a page without a phone, write `data-touch` on its `<html>`, open it in
Floti and drag its panel or pane as narrow as it goes. Take the attribute off
before you publish: it would give the desktop the phone's sizes.

### Background

`background` is the plugin's code with no surface. It starts when the plugin
is turned on and runs until it is turned off, whether or not any of its
pages are open - the place to poll, to keep a badge current, to answer
commands and to answer its [tools](#tools-for-sessions).

It is a module, `.js` or `.mjs`, and the host runs it on the
plugin's computer, in a V8 isolate of its own, with no window:

```json
"background": "background/main.js"
```

```js
// background/main.js: floti is a global here, as in a page.
void floti.status.set({ text: 'Watching' })
floti.on('command', ({ id }) => {
  if (id === 'sync') void sync()
})
```

What it can reach:

- `floti`: `fetch` (to `network` and the plugin's service), `exec`,
  `status.set`, `badge.set`, `settings.get`, `secrets.state`,
  `links.update`, `links.remove`, `tools.handle`, and `on` for `settings`, `secrets`, `command` and
  `sessions`. `context.surface` is `background` and `visible` is false.
- `BroadcastChannel`, which reaches its pages wherever they are drawn, and
  which they reach it by.
- `setTimeout`, `setInterval` and their clears, `console` (kept as the
  plugin's log lines in Settings), and the language's and the web's data
  types: `URL`, `Headers`, `TextEncoder`, `AbortController` and the like.
- The plugin's own files, by `import` with a relative path (`./`, `../`).

What it cannot:

- Draw anything: there is no DOM, `window` or `document`.
- Keep anything in the browser: there is no `localStorage` or IndexedDB. Keep
  state in the plugin's service, or ask a page for it.
- Reach out on its own: no global `fetch` (only `floti.fetch`), no file
  system, no sockets and no processes but `floti.exec`'s.
- Import anything but its plugin's own files: a bare name (`lodash`), `node:`,
  `npm:`, a URL or a path outside the folder is refused. A background that
  uses packages is bundled into an ES module whose imports are relative.
- Ask for a window: `floti.open`, `floti.tabs.open`, `floti.secrets.request`,
  `floti.sessions.start` and `floti.sessions.list` reject with `unavailable`.
  It hears the sessions through `floti.on('sessions')`.

A module that throws as it starts, or uses more than 128 MB, is stopped, and
Settings says so. **Reload** starts it again.

### Status bar item and badge

```js
await floti.status.set({ text: '3 failing', tone: 'danger', tooltip: 'Runs in the last hour' })
await floti.status.set(null) // takes it away

await floti.badge.set(3) // a count on the rail button; null or 0 takes it away
```

`tone` is `neutral`, `accent`, `success`, `warn` or `danger`. The text is up to
80 characters. Pressing the item opens the plugin's rail panel, or its page in
Settings when it has none. A badge over 99 is drawn as 99+.

Both belong to the plugin, not to the page that set them: any of its pages can
change them. When the background crashes, Floti takes both away rather than
keep showing what stopped code said.

### Commands

```json
"commands": [
  { "id": "open-runs", "title": "Open runs", "tab": "runs" },
  { "id": "sync", "title": "Sync now" }
]
```

Each appears in the command palette (Ctrl+Shift+P, or Cmd+Shift+P on macOS)
under the plugin's name. A command with a `tab` opens that page. One without
arrives as the `command` event: at the background when there is one, and
otherwise at the rail panel, which Floti opens first. A command with neither a
`tab` nor a background or rail panel to receive it is refused.

```js
floti.on('command', ({ id }) => {
  if (id === 'sync') sync()
})
```

## Settings

Floti draws a page for the plugin in Settings, from `settings`:

```json
"settings": [
  { "key": "server", "type": "text", "label": "Server", "default": "https://ci.example.com", "placeholder": "https://..." },
  { "key": "limit", "type": "number", "label": "Runs shown", "default": 20, "min": 1, "max": 100 },
  { "key": "failedOnly", "type": "toggle", "label": "Failed runs only", "default": false },
  { "key": "order", "type": "select", "label": "Order", "options": [{ "value": "new", "label": "Newest first" }], "default": "new" },
  { "key": "token", "type": "secret", "label": "Token", "secret": "ci-token", "description": "A personal access token." }
]
```

Every setting has a `key`, a `label` and an optional `description`. A `secret`
setting holds no value: it shows whether the secret it names is stored, with a
button to add it.

```js
const values = await floti.settings.get() // { server: '...', limit: 20, failedOnly: false, order: 'new' }
floti.on('settings', (values) => apply(values))
```

A setting the user has not changed reads as its `default`, or `null` without
one. `secret` settings are not among the values: a page asks
`floti.secrets.state` instead.

## The bridge: `window.floti`

Floti puts `window.floti` on every page of a plugin it serves, before the
page's own scripts run. Calls made before it has connected to Floti wait for
it rather than fail. It cannot be redefined, so in a classic (non-module)
script use the global `floti` as it is: a top-level `const floti` or
`let floti` of your own is a SyntaxError and stops the whole file.

A page's calls - `fetch`, `exec`, settings, secrets, sessions and tools - run
on the computer the plugin is on. What concerns only the page on screen stays
where it is drawn: its surface, the theme, writing to the clipboard and
opening a link as a web page. A background module has `floti`
too, less what needs a window: see [Background](#background).

| member | what it does |
| --- | --- |
| `apiVersion` | `2`. |
| `context` | `{ plugin, surface, name, params }`: where this page is running. `surface` is `panel`, `tab` or `background`; `name` is its key in `panels` or `tabs`. It never changes for the life of the page. |
| `theme` | The current theme. See [Theme and styling](#theme-and-styling). |
| `visible` | Whether the surface is on screen. Always false for the background. |
| `onHostComputer` | Whether this page is drawn on the computer the plugin runs on. See [Where a page runs](#where-a-page-runs). |
| `fetch(input, init?)` | `fetch`, sent by Floti. See [Network](#network). |
| `exec(name, args?, options?)` | Runs a program from `exec`. See [Programs](#programs). |
| `open(url)` | Opens an `https` address as a web page in Floti, from a click. See [Opening a link](#opening-a-link). |
| `tabs.open(tab, params?, options?)` | Opens one of the pages in `tabs`. `options`: `title`, and `preview` to open it as the preview the next one replaces. |
| `links.update(tab, params, change)` | Changes the `title` or `note` of a link the plugin's tools left in sessions. See [Leaving a link in the session](#leaving-a-link-in-the-session). |
| `links.remove(tab, params?)` | Takes such a link away from every session. |
| `surface.setTitle(title)` | Names a page of `tabs`; null puts back the manifest's. No effect in a sidebar panel. |
| `surface.keep()` | Keeps a page opened as a preview. No effect on one that stays, or in a sidebar panel. |
| `status.set(item)` | The status bar item, or null. |
| `badge.set(count)` | The rail badge, or null. |
| `settings.get()` | Every setting's value. |
| `secrets.state(key)` | `ready` or `missing`. |
| `secrets.request(key)` | Opens Floti's dialog for adding the key, scoped to this plugin. Resolves with the state once it closes. |
| `sessions.start({ cwd, prompt, name? })` | Asks to start a session, from a click. See [Starting a session](#starting-a-session). |
| `sessions.list()` | The sessions Floti started since it opened. See [Seeing sessions](#seeing-sessions). |
| `tools.handle(name, handler)` | Answers one of the tools `agent` declares. In the background only. See [Tools for sessions](#tools-for-sessions). |
| `on(event, listener)` | Subscribes; returns the function that unsubscribes. |

Events:

| event | data |
| --- | --- |
| `theme` | The new `FlotiTheme`. The page's CSS variables have already changed. |
| `visibility` | Whether the surface is now on screen. |
| `settings` | Every setting's value, after the user changed one. |
| `secrets` | Every declared key's state, after one was stored, permitted or removed. |
| `command` | `{ id }`: a command with no `tab` was chosen. |
| `action` | `{ id }`: a panel header action was pressed. Panels only. |
| `sessions` | Every session, as `sessions.list()` answers, after one started, ended, was renamed or changed what it is doing. Needs `"list"` in `sessions`. |

### Where a page runs

A plugin runs on one computer: its [service](#services), its
[programs](#programs) and its background run there, and its data lives
there. Its pages can be drawn on another. `floti.onHostComputer` says
whether this page is drawn on the plugin's computer. It is `true` in Floti on
that computer, is there from the page's first script, and never changes for
the life of the page.

A page drawn elsewhere hides what only makes sense on the plugin's computer.
Revealing a file runs a program there, so from another computer it would open
a window nobody is looking at:

```js
revealButton.hidden = !floti.onHostComputer
revealButton.addEventListener('click', () => floti.exec('explorer', [`/select,${file}`]))
```

Every call that runs on the plugin's computer - `fetch` to the service,
`exec`, settings, secrets and sessions - is a network round trip from a page
drawn elsewhere. See [The plugin's own service](#the-plugins-own-service).

### Errors

A call that fails rejects with an `Error` whose `code` says why:

| `code` | meaning |
| --- | --- |
| `not-declared` | The URL, program, page or secret is not in the manifest. |
| `secret` | A `{{key}}` is not stored, not permitted for this plugin, or not bound to the request's host. |
| `network` | The request could not be made or did not complete. |
| `timeout` | No answer in time. |
| `invalid` | The arguments were not what the method takes. |
| `unavailable` | The plugin is turned off, or Floti is shutting down. |
| `service` | The service is not running and could not be started. |
| `not-found` | A program `exec` names is not on this computer. |
| `not-allowed` | The call needs a click or key press the user just made in the page, and there was none. |
| `busy` | The same request is already waiting on the user, or the plugin opened a link a moment ago. |

A call cancelled through an `AbortSignal` rejects with a `DOMException` named
`AbortError`, as `fetch` does.

```js
try {
  await floti.exec('git', ['status'])
} catch (error) {
  if (error.code === 'not-found') showInstallHint()
  else throw error
}
```

## Network

A plugin page has no network of its own: its Content-Security-Policy says
`connect-src 'none'`, so `fetch`, `XMLHttpRequest`, `WebSocket` and
`EventSource` all fail. `floti.fetch` is the way out, and it reaches only the
origins in `network`:

```json
"network": ["https://api.github.com", "https://*.example.com", "http://127.0.0.1:8080"]
```

An origin is a scheme, a host and an optional port, with no path. `*.` in
front of a domain means every subdomain of it, and not the domain itself.

```js
const response = await floti.fetch('https://api.github.com/user', {
  headers: { authorization: 'Bearer {{github-token}}' }
})
const user = await response.json()
```

It takes what `fetch` takes and returns a `Response`. What differs:

- **Redirects** are followed by Floti one hop at a time, and every hop is
  checked against `network` again. A redirect to an origin the manifest does
  not list fails with `not-declared`. A redirect to another origin drops
  `Authorization`, `Cookie` and `Proxy-Authorization`. `redirect: 'manual'`
  returns the redirect itself, with its status and headers, and
  `redirect: 'error'` fails on one.
- **No cookies** are sent or kept, and nothing is cached.
- **Limits**: a request body of 16 MB, a response of 32 MB, 20 redirects, two
  minutes for the whole request.
- **Certificates**: a self-signed certificate is accepted on loopback
  (`127.0.0.1`, `localhost`, `::1`) only.

### The plugin's own service

`service:/path` is a request to the plugin's [service](#services), on the port
Floti gave it, with its token. It needs no `network` entry:

```js
const health = await (await floti.fetch('service:/health')).json()
```

A page drawn on another computer than the plugin's (`floti.onHostComputer` is
false) pays a network round trip for every `service:` request, and for every
other bridge call that runs on the plugin's computer. Load the data once, then
filter and sort it in the page; never call the service on every keystroke. A
page that does so feels the same from anywhere:

```js
const items = await (await floti.fetch('service:/items')).json()
search.addEventListener('input', () => {
  render(items.filter((item) => item.title.includes(search.value)))
})
```

## Secrets

A secret is a value - a token, an API key - the user stores in Floti, encrypted
on their computer. A plugin declares the keys it uses and writes them as
`{{key}}`; Floti puts the value in on the way out. **The page never sees the
value**, so a page that renders untrusted content cannot leak it.

```json
"secrets": ["github-token"]
```

`{{key}}` is replaced in:

- a request URL's path and query (never its scheme, host or port),
- a request header's value (never its name; a value with a line break is
  refused),
- a request body that is text: written as a JSON string's contents for
  `application/json`, form-encoded for `application/x-www-form-urlencoded`,
  and as it is for any other text,
- the environment of a program or the service, in the manifest's `env`.

Each stored secret is bound to the hosts it may be sent to and the plugins
that may use it, and the user chooses both. A request that would send a secret
anywhere else fails with `secret` before it is sent. A URL a server supplies -
a redirect's `Location` - is never searched for `{{key}}`, so a server cannot
ask for a secret by name. Requests to the plugin's own service may not carry
secrets; the service gets them through its environment.

When a secret is missing, ask for it:

```js
if ((await floti.secrets.state('github-token')) === 'missing') {
  await floti.secrets.request('github-token') // Floti's dialog, scoped to this plugin and its hosts
}
```

`missing` also covers a secret that is stored but not permitted for this
plugin: another plugin's secrets are not the page's business. If the computer
cannot encrypt, Floti stores no secrets at all.

## Programs

```json
"exec": {
  "git": "git",
  "lint": { "command": "tools/lint.cmd", "args": ["--json"], "env": { "API_TOKEN": "{{ci-token}}" } }
}
```

```js
const { exitCode, stdout, stderr, timedOut } = await floti.exec('git', ['log', '-1', '--format=%s'])
```

- A program is a name looked up on `PATH`, a path with a slash relative to the
  plugin folder, or an absolute path. The page names the program by its key in
  `exec`, never by a path.
- There is **no shell**. Arguments go to the program as an array, so text a
  user typed is an argument, never a command. A `.cmd` or `.bat` file runs
  through `cmd.exe` with its arguments quoted for it.
- The program runs in the plugin folder, with the user's environment (less
  Floti's own internals) and the manifest's `env`.
- `options`: `stdin` (a string written and closed), `timeoutMs` (default 60
  seconds, at most 10 minutes). A program that times out is stopped with
  everything it started, and resolves with `timedOut: true`.
- A non-zero exit is an answer, not an error. Output is limited to 16 MB per
  stream, and a plugin may have 8 programs running at once.

A plugin that declares programs or a service is marked in Settings as one that
**runs programs on this computer**: what it runs runs with the user's rights.

## Services

One long-running process, started and stopped by Floti:

```json
"service": { "node": "service/main.mjs", "start": "demand" }
```

- `node` is a script in the plugin folder, run by the Node inside Floti - the
  user needs no Node install. `command` is any program instead. Each takes
  `args` and `env`.
- It is given `FLOTI_SERVICE_PORT` to listen on, on `127.0.0.1`,
  `FLOTI_SERVICE_TOKEN`, and `FLOTI_PLUGIN_ID`. Every request from Floti carries
  the token as the `Floti-Service-Token` header; answer anything without it with
  401.
- `start: "demand"` (the default) starts it on the first `service:` request;
  `"enable"` starts it with the plugin. It has 20 seconds to start listening.
- It is restarted after a crash, after 1 second and then twice as long each
  time up to 30 seconds. Five crashes inside a minute and Floti stops trying
  until the plugin is reloaded.
- It is stopped, with everything it started, when the plugin is turned off,
  reloaded or removed, and when Floti quits.
- It runs on the plugin's computer, and a page drawn on another one pays a
  network round trip for each request to it: load data once and filter it in
  the page. See [The plugin's own service](#the-plugins-own-service).

```js
// service/main.mjs
import { createServer } from 'node:http'

createServer((req, res) => {
  if (req.headers['floti-service-token'] !== process.env.FLOTI_SERVICE_TOKEN) {
    res.writeHead(401).end()
    return
  }
  res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify({ ok: true }))
}).listen(Number(process.env.FLOTI_SERVICE_PORT), '127.0.0.1')
```

Its output goes to the plugin's log in Settings.

## Tools for sessions

A plugin can give the sessions Floti starts tools to call: read its
state, change it, start its work. Floti serves them to each session as an MCP
server of the plugin's own, `floti-plugin-<id>`, the way it serves its own
browser tools. The background answers every call.

```json
"background": "dist/background.js",
"agent": {
  "instructions": "The user's items. List them before adding one, so you do not add one that is already there.",
  "tools": {
    "list_items": {
      "description": "Lists the items, newest first, each with its id, title and whether it has been read.",
      "inputSchema": {
        "type": "object",
        "properties": { "unreadOnly": { "type": "boolean", "description": "Only the unread ones." } }
      },
      "readOnly": true
    },
    "create_item": {
      "description": "Adds an item, unread, and answers with it.",
      "inputSchema": {
        "type": "object",
        "properties": { "title": { "type": "string" } },
        "required": ["title"]
      }
    }
  }
}
```

```js
// The background module. Register as it starts, before anything it awaits.
floti.tools.handle('list_items', async (args) => {
  const items = await listItems({ unreadOnly: args.unreadOnly === true })
  return items.map(({ id, title, read }) => ({ id, title, read }))
})

floti.tools.handle('create_item', async (args, { session, signal }) => {
  if (typeof args.title !== 'string' || args.title.trim() === '') throw new Error('create_item needs a title.')
  return createItem(args.title.trim(), { createdBy: session.name, signal })
})
```

- `agent` needs `background`: the background is the one code running
  whenever a session might call.
- `instructions` go into the session's system prompt, after a line saying the
  tools come from this plugin. Say when to reach for them and how they fit
  together. 2000 characters at most, as is each `description`.
- Tool names are lower-case letters, digits, `_` and `-`, starting with a
  letter. A session calls `list_items` as `mcp__floti-plugin-<id>__list_items`,
  and that whole name may be 64 characters at most; `floti-plugin validate`
  names the length and the limit.
- `inputSchema` is JSON Schema with `type: "object"`; without one a tool takes
  no arguments. Floti passes it to the session as written and does **not** check
  a call's arguments against it, so a handler treats them as untrusted input.
- What a handler returns is what the session reads: a string as it is,
  `undefined` as `Done.`, anything else as JSON. 1 MB at most. What it throws
  is a failed call, and the error's message is what the session reads.
- The second argument says who is calling: `session.id` (the same for every
  call one session makes, and meaningless outside Floti), `session.name` (as
  its panel shows it) and `session.cwd` (its working directory). The session's
  conversation is never shared with a plugin.
- `link` leaves a link to one of the plugin's pages in the session that calls.
  See [Leaving a link in the session](#leaving-a-link-in-the-session).
- `signal` aborts when nobody is waiting any more: the user interrupted the
  session, it ended, or the plugin was turned off or reloaded. Hand it to
  `floti.fetch` so the request stops too.
- A call that arrives before its handler is registered waits up to 15 seconds
  for it. A call answers within 10 minutes or fails.
- Claude Code asks the user before a session runs a tool, as it does for any
  MCP tool, unless the user has allowed it. Mark a tool `"readOnly": true` when
  it only reads and changes nothing, and the sessions Floti starts call it
  without asking; the plugin's page in Settings marks it read-only. A rule the
  user wrote to deny it still wins. Mark nothing that writes: the user trusts
  the mark without seeing each call.

The tools are on while the plugin is, for sessions started after that. The
user can turn them off on the plugin's page in Settings, which takes them from
sessions already running too. Each call is noted in the plugin's log with the
session that made it.

### Leaving a link in the session

A tool can leave a link to one of the plugin's pages in the session that calls
it, so what the session works on is one press away from its chat:

```js
floti.tools.handle('get', async ({ id }, call) => {
  const item = await getItem(id)
  if (typeof call.link === 'function') {
    await call.link({ tab: 'item', params: { id }, title: item.title, note: item.state, text: id })
  }
  return item
})

// Later, wherever the item changed: in the background or on a page.
await floti.links.update('item', { id }, { note: 'Done' })
await floti.links.remove('item', { id })
```

- The link stands beside the session's chat, where its artifacts are, with the
  plugin's icon, the `title` and the `note` in muted text, and in the list of
  every session above it. Pressing it opens the page as `floti.tabs.open` does,
  or brings forward the one open with the same parameters. On a phone it is
  there when the page is marked `mobile`.
- `text` is what the page is called in a conversation, such as `API-12`.
  Wherever it stands as a word in the session's chat, but for code, it is a
  link to the page. Choose words that mean nothing else.
- Linking the same tab with the same `params` again gives it what is said now
  and moves it first. `update` changes what is said, wherever the link is, and
  leaves it in its place: a `note` of null takes the note away.
- `tab` must be in the manifest's `tabs` (`not-declared` otherwise), and
  `params` are as `floti.tabs.open` takes them. A `title` longer than 120
  characters is cut, and a `note` or `text` longer than 60.
- A session keeps the 50 links left in it last. They are there after a restart
  and when it is resumed, and out of view while the plugin is off. The user can
  take one away from a list; it is back when it is linked again.
- A plugin reaches only its own links, and is told nothing of who has one.
- Link what the session is working on, not everything a tool lists.

## Starting a session

A plugin whose `sessions` lists `"start"` can ask Floti to start a
session in a folder, with a first message:

```js
button.addEventListener('click', async () => {
  const result = await floti.sessions.start({ cwd: 'C:\\work\\api', prompt: 'work on API-12', name: 'API-12' })
  if (result === 'started') showStarted()
})
```

- Only from a click or key press the user just made in one of its pages: call it
  from the handler. Anything else rejects with `not-allowed`, and the
  background cannot ask at all.
- Floti shows the folder, the message and the command it will run, and the user
  starts it or cancels. It resolves `started` once the session's panel is open,
  and `cancelled` when the user said no, or the page went away first. One
  request at a time: a second while the first is on screen rejects with `busy`.
- `cwd` is an absolute path to a folder that exists. `prompt` is one line of
  up to 2000 characters, with no `"` (a Windows command line cannot carry one
  intact) and not starting with `-` (`claude` would read it as a flag). `name` names the
  session, up to 60 characters; the folder's name when absent.
- The message is the session's first, said once, as if typed when it opened.
  After that the session is the user's: a plugin cannot type into it, read it,
  or end it.

## Seeing sessions

A plugin whose `sessions` lists `"list"` can see the sessions Floti
started since it opened, running and ended, from any of its pages:

```js
const show = (sessions) => {
  const mine = sessions.find((session) => session.id === task.sessionId)
  status.textContent = mine === undefined ? 'Not running' : mine.state === 'ended' ? 'Ended' : mine.activity ?? 'Running'
}
show(await floti.sessions.list())
floti.on('sessions', show)
```

Each session is:

| field | |
| --- | --- |
| `id` | The id a tool call from this session carries as `session.id`, so a plugin that offers tools can tell which session is working on what. It means nothing outside Floti and does not survive a restart. |
| `name` | What its panel is called now. |
| `cwd` | The folder it is working in. |
| `state` | `running` or `ended`. |
| `activity` | What Claude Code says it is doing: `busy`, `idle` (finished, waiting for the user's next message), `waiting` (for the user to answer something) or `shell`. Null when it has ended, or when Floti cannot tell. |
| `activitySince` | Epoch ms that activity has held since, or null. For an idle session, when it last finished working. |
| `startedAt`, `endedAt` | Epoch ms; `endedAt` is null while it runs. |

- The list is oldest first. An ended session stays in it after its panel
  closes, for the rest of the run; Floti keeps the last 100 that ended.
- The `sessions` event carries the whole list again whenever any of it
  changes.
- Nothing of a session's conversation is in it: no prompts, no output, no
  transcript, and not what a waiting session is asking.
- Only sessions Floti started. A `claude` run in another terminal is not listed.

## Opening a link

`floti.open(url)` opens a web page in a panel of Floti's:

```js
link.addEventListener('click', (event) => {
  event.preventDefault()
  floti.open(link.href).catch(showProblem)
})
```

- Only from a click or key press the user just made in one of its pages: call it
  from the handler. Anything else rejects with `not-allowed`.
- `https` addresses only, with no user name or password in them, up to 2048
  characters. Anything else rejects with `invalid`.
- One link a second: a second call sooner, a double click's, rejects with
  `busy`.
- It resolves once Floti has the address, not once the page has loaded. The
  page goes where any address typed in a web page's panel may go: when the user
  has kept the browser to this computer, the panel says so instead of loading.
- The page is the user's, signed in wherever they are signed in. The plugin
  cannot read it, drive it or close it, and nothing it does there reaches the
  plugin. No manifest field is needed.

## Theme and styling

Floti injects its primitives stylesheet at the top of every page's `<head>`,
before the plugin's own styles, and writes the theme onto `<html>`:

- `--floti-<token>` for each of the theme's colours: `bg`, `surface`,
  `surface-raised`, `surface-sunken`, `hover`, `active`, `border`,
  `border-strong`, `fg`, `fg-muted`, `fg-subtle`, `accent`, `accent-fg`,
  `accent-soft`, `accent-soft-hover`, `accent-text`, `success`, `warn`,
  `danger`, and the categorical palette, `hue-blue`, `hue-teal`, `hue-green`,
  `hue-amber`, `hue-orange`, `hue-red`, `hue-pink` and `hue-violet`;
- `--floti-radius` (the corner setting) and `--floti-radius-well` (one pixel
  rounder, for controls);
- `--floti-row-y` and `--floti-line`, which follow the density setting, and
  `data-density="comfortable|compact"`;
- `--floti-font-sans` and `--floti-font-mono`;
- the sizes of text and controls, which follow `data-touch`: see
  [On a phone](#on-a-phone);
- `data-theme="dark|light"`, a `dark` class for dark themes, and
  `color-scheme`, so native controls match.

All of it changes in place when the user changes the theme, with no reload;
the `theme` event follows. A page's `body` already has the ground of the place
it is in: `bg` on a computer, `surface` on a phone. `--floti-ground` is that
colour, for a header or a bar the page's content scrolls under. `floti.theme.tokens` lists the same
colours by the same names (`ThemeTokenName`).

**The categorical palette** is for telling apart things of one kind that have
no order or status: projects, tags, the series of a chart. Never use it for a
status (that is `data-tone`), a selection or emphasis. Store the hue's name
(`PaletteHue`: `"blue"`, `"teal"`, `"green"`, `"amber"`, `"orange"`, `"red"`,
`"pink"`, `"violet"`), never a colour value, and draw it with `data-hue` or
`var(--floti-hue-<name>)`, so it is the right shade in every theme. A hue is
never a filled area, and never the only thing telling two items apart: they
differ in their names too.

```html
<span class="floti-tag" data-hue="blue">Website</span>
<span class="floti-dot" data-hue="orange"></span>
```

The primitives, so a plugin looks like the rest of Floti without copying it:

| class | what it is |
| --- | --- |
| `floti-button` | A button. `data-variant="primary"` (outlined in the accent), `"ghost"`, `"danger"`. |
| `floti-icon-button` | A 24px icon button (48px on a phone). `aria-pressed="true"` for a toggled one. |
| `floti-input`, `floti-select`, `floti-textarea` | Fields in Floti's sunken well. `aria-invalid="true"` marks one wrong. |
| `floti-list`, `floti-row` | A list and its rows. `aria-selected="true"` or `aria-current` marks the chosen row. |
| `floti-chip` | A borderless count or status, in a tone: `data-tone="accent|success|warn|danger"`. `data-hue="<name>"` draws it in a palette hue instead. |
| `floti-state` | The one outlined pill: a single word that is a thing's whole status. Takes `data-tone`. |
| `floti-dot` | A 6px dot in a tone, or in a palette hue with `data-hue="<name>"`. |
| `floti-tag` | A hairline pill; `data-tone="accent"` for a kind; `data-hue="<name>"` for a palette tag, the hue's tint behind its text. |
| `floti-bar` | A row along the top of a page, with a hairline under it. |
| `floti-rule` | A divider that fades at its ends. |
| `floti-caps` | The small capitals label over a section. |
| `floti-meta` | A row's second line, a hint, a time. |
| `floti-mono` | Machine data: a path, a hash, a size. |
| `floti-empty` | An empty state, with `floti-empty-icon`, `floti-empty-title`, `floti-empty-text` and `floti-empty-actions` inside. |

The primitives are in a CSS layer named `floti`, so **any unlayered CSS in the
plugin wins over them**, whatever its specificity. For Tailwind, the layer
order is declared as `theme, base, floti, components, utilities`: Tailwind's
reset does not undo the primitives, and its utilities override them, so
`class="floti-button px-4"` gets the padding.

## Frameworks

A plugin page is a web page, so any framework that builds one works, or none.
The SDK has helpers that keep Floti's state current in a page: stores that work
anywhere, and React hooks and Vue composables built on them. Each is optional.

### Stores

`@floti-dev/plugin-sdk/stores` has Floti's state as stores:

| store | value |
| --- | --- |
| `theme` | The current `FlotiTheme`. |
| `visible` | Whether the surface is on screen. |
| `settings` | Every setting's value: null until read, then kept current. |
| `secret(key)` | A declared key's state, `ready` or `missing`: null until read. `request()` opens Floti's dialog for adding the key and resolves with the state once it closes. The same key is always the same store. |

A store's `subscribe(run)` calls `run` with the value at once and again on
every change, and returns the function that unsubscribes. `current` is the
value now. However many subscribe, a store reads once and listens once; when
the last subscriber leaves it forgets the value, so the next one starts from
null rather than from something nothing kept current.

```js
import { settings } from '@floti-dev/plugin-sdk/stores'

const stop = settings.subscribe((values) => {
  if (values !== null) render(values)
})
```

`command` and `action` are events, not state, so they have no store:
`floti.on` already returns the function that unsubscribes, which is what every
framework's cleanup takes.

### Svelte

The stores are Svelte stores, so there is no Svelte entry. Read them with `$`:

```svelte
<script>
  import { onMount } from 'svelte'
  import { secret, settings } from '@floti-dev/plugin-sdk/stores'

  const token = secret('github-token')
  onMount(() =>
    floti.on('action', ({ id }) => {
      if (id === 'refresh') reload()
    })
  )
</script>

{#if $token === 'missing'}
  <button class="floti-button" onclick={() => token.request()}>Add token</button>
{:else if $settings !== null}
  <!-- ... -->
{/if}
```

`get` and `derived` from `svelte/store` take them too, and in a `.svelte.js`
module `fromStore(settings).current` reads one as state.

### Vue

`@floti-dev/plugin-sdk/vue` has composables that return refs:

```vue
<script setup>
import { useFlotiEvent, useFlotiSettings, useFlotiTheme, useFlotiVisible, useSecret } from '@floti-dev/plugin-sdk/vue'

const settings = useFlotiSettings() // null until read, then kept current
const visible = useFlotiVisible()
const theme = useFlotiTheme()
const [token, requestToken] = useSecret('github-token') // 'ready' | 'missing' | null
useFlotiEvent('action', ({ id }) => {
  if (id === 'refresh') reload()
})
</script>

<template>
  <button v-if="token === 'missing'" class="floti-button" @click="requestToken()">Add token</button>
</template>
```

Each subscription ends with the `setup()` or `effectScope()` it was made in.
`useSecret` also takes a ref or a getter, and follows the key when it changes.

### React

`@floti-dev/plugin-sdk/react` has hooks:

```tsx
import { useFlotiEvent, useFlotiSettings, useFlotiTheme, useFlotiVisible, useSecret } from '@floti-dev/plugin-sdk/react'

function Panel() {
  const settings = useFlotiSettings() // null until read, then kept current
  const visible = useFlotiVisible()
  const theme = useFlotiTheme()
  const [token, requestToken] = useSecret('github-token') // 'ready' | 'missing' | null
  useFlotiEvent('action', ({ id }) => {
    if (id === 'refresh') reload()
  })
  if (token === 'missing') return <button className="floti-button" onClick={() => void requestToken()}>Add token</button>
  // ...
}
```

React 18 or later and Vue 3.3 or later are optional peer dependencies; the
stores need neither, and nothing else in the SDK needs them.

## TypeScript

```ts
import type { FlotiBridge, FlotiBackground, FlotiContext, PluginManifest } from '@floti-dev/plugin-sdk'
```

`FlotiBridge` is a page's bridge; `ApiVersion` is `2`. For the pages, once in
the project (a `.d.ts`, or `types` in `tsconfig.json`):

```ts
/// <reference types="@floti-dev/plugin-sdk/global" />
```

which types `window.floti` and the global `floti`.

A background module has a `floti` of its own (`FlotiBackground`),
whose calls that need a window are typed as promises that reject. Check it
apart from the pages, with a `tsconfig.json` of its own whose `lib` has no
DOM (`["ES2023", "WebWorker"]` is the closest to what it has), and:

```ts
/// <reference types="@floti-dev/plugin-sdk/background" />
```

`@floti-dev/plugin-sdk/manifest` is the validator itself, for a build
that wants to check the manifest.

## Keyboard

Keys pressed in a plugin page go to that page. So that Floti's shortcuts still
work from inside a plugin - Ctrl+N, Ctrl+P, Ctrl+Tab and the rest, which are
Cmd+N, Cmd+P and Ctrl+Tab on macOS - the bridge passes on a key with Ctrl, Alt
or the Windows key (Cmd on macOS) held **after the page's own handlers have
run, unless one of them called `preventDefault()`**. A page that binds a
shortcut of its own calls `preventDefault()` and keeps it.

The page's own editing keys are never passed on: Ctrl+A, C, V, X, Y and Z
(Cmd+A, C, V, X, Y and Z on macOS), and AltGr combinations, which many
keyboards type characters with. On macOS a character typed with Option, such
as Option+E for an accent, is the page's too.

## Errors and crashes

- **The plugin will not load**: Settings > Plugins lists it with the reason -
  a manifest problem, an `apiVersion` this Floti does not speak, a page or
  background module that is missing because the plugin is not built. Its
  surfaces do not appear.
- **A page does not start** (it is missing, or is not a page Floti served):
  its panel shows that, in its own place, with **Reload**.
- **A page crashes**: every surface of the plugin that shared its process
  shows that it stopped, with **Reload** and a link to the plugin's Settings.
  Floti and other plugins are unaffected.
- **The background module crashes** (it threw as it started, or ran out of
  memory): Settings says so, and **Reload** starts it again. Its pages keep
  working.
- The plugin's page in Settings has its **log** - the last 1,000 lines its
  programs and service printed, and what Floti noted about it - and the memory
  and CPU its processes are using.

## What a plugin cannot do

- **Reach the network directly.** Only `floti.fetch`, only to `network`. A
  background module has no network, files or processes of its own either.
- **Run code it did not ship.** Pages may load scripts, styles, images, fonts
  and workers from their own origin only. No inline scripts, no `eval`, no
  remote scripts.
- **Frame anything.** A page cannot contain another frame, and cannot navigate
  off its own origin.
- **Open windows or dialogs.** No popups, no `alert`, `confirm` or `prompt`,
  no downloads. Writing text to the clipboard is the one browser permission a
  page has. A link opens as a web page in Floti through `floti.open`, from a
  click.
- **Post notifications**, or reach into an agent session: a session can
  call a plugin's tools, but a plugin cannot send a running session anything
  or read its conversation. It can ask to start one with a first message,
  which the user sees and agrees to first, and see which are running and
  whether each is working.
- **See a secret's value**, or another plugin's anything.
