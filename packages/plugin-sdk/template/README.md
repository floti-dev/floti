# My plugin

A Floti plugin at apiVersion 2: a rail icon that opens a sidebar panel, a page
the panel opens beside the session, and a background module that counts those
pages on the rail icon and gives sessions a tool, `make_page`, which leaves a
link to a page beside the session that calls it. Plain HTML and JavaScript, so there is nothing to build.

```
floti-plugin.json    the manifest
icon.svg            the rail icon, drawn in the rail's own colours
pages/panel.*       the sidebar panel
pages/tab.*         the page it opens, which the manifest lists in `tabs`
pages/style.css     layout; colours and controls come from Floti
background/main.js  the background module, run by the host with no page open
package.json        the SDK, for the manifest schema and floti-plugin validate
```

## Run it

In Floti, open Settings > Plugins > Add folder and pick this folder. The icon
appears on the rail.

Floti watches the manifest and the folders its pages are in. Save a file and
the plugin reloads.

## Where it runs

The plugin runs on one computer, and its pages can be drawn on another. Its
pages call the bridge as `floti`; `background/main.js` runs on the plugin's
computer, in an isolate with `floti`, BroadcastChannel and timers and
nothing else - no DOM, files, network or processes of its own. The panel
tells it about each page it opens on a BroadcastChannel, which reaches the
background wherever the panel is drawn.

`floti.onHostComputer` says whether this page is on the plugin's computer; hide
what only makes sense there, such as revealing a file. From another computer
every `service:` request is a network round trip, so load the data once and
filter it in the page rather than calling the service on every keystroke.

## On a phone

`"mobile": true` on the panel and on the page says each works on a phone, so
Floti lists them there. To see how they look, put `data-touch` on a page's
`<html>`, make its panel or pane as narrow as it goes, and take it off again.
The guide's "On a phone" says what differs there.

## Check it

```
npm install
npm run validate
```

says what Floti would say about the manifest and the files it names, without
starting Floti. `npm install` also puts the SDK where the manifest's `$schema`
points, so your editor completes and checks `floti-plugin.json`. Floti itself
needs neither: it runs the plugin from this folder as it is.

The authoring guide is the README of `@floti-dev/plugin-sdk`, in
`node_modules/@floti-dev/plugin-sdk/README.md` once it is installed.
