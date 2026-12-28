---
name: floti-artifacts
description: Make, find, change or share an artifact - a page (report, plan, chart, mockup) Floti keeps and opens on any device.
---

Make an artifact of what the user will look at, keep or share. When a few lines answer them, reply in the chat instead.

## Make

1. Write `.floti/artifacts/<name>/index.md` in your folder, or `index.html`. Markdown is cheapest and is styled for you: use it for text, tables and charts. Use HTML for layout or interaction.
2. `artifact_publish` {path, title, summary}: `path` is that file, `summary` one line. Fix what it says is wrong and publish again with the `id` it gave and `from`, its version. It opens beside the session, so don't repeat the page in the chat.

An HTML page starts like this; publishing adds the two `floti/` files:

```html
<!doctype html>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width">
<title>Build times</title>
<link rel="stylesheet" href="floti/page.css">
<script src="floti/chart.js" defer></script>
```

`page.css` styles plain HTML for light, dark, phone and desktop. Write plain elements, and CSS only for what it lacks, with its colors: `--bg --fg --muted --line --fill --accent --ok --warn --bad`. Its classes:

- `grid`: its children side by side, as many as fit
- `card`, `note`: a filled block, a remark
- `stat`: a label with its number in `<b>`
- `num` on a `th` or `td`: a column of numbers
- `tag`, `muted`, `ok`, `warn`, `bad`: on any text

A chart is CSV in the page, Markdown or HTML; its first line is always the column names:

```html
<floti-chart type="bar" title="Time by step" unit="min">
Step,Before,After
Install,2.3,0.5
Compile,2.1,1.5
</floti-chart>
```

`type` is `bar`, `line` or `area`; add `stacked` to stack the series. `starter.html`, beside this file, shows all of it in use.

## What a page cannot do

- Load anything from the internet, or `fetch`: put data in the page, and pictures, CSS and scripts beside it. No `type="module"` with a `src`.
- Keep anything: no storage, cookies or forms. What needs a server is a dev server; share its port.

## Change

`artifact_edit` {id} puts the newest source in your folder and gives its path and version. Edit only what changes, then `artifact_publish` {path, id, from: that version}. If it is refused for a newer version, move your copy away, call `artifact_edit` again and make your change there. A change is a new version, never a new artifact. `artifact_delete` {id} deletes one, only when the user asks.

## Share

Only when the user asks: `share_link` {artifact: id}, for their own devices, or `public` for anyone. `share_stop` {artifact: id} ends both. A link always shows the newest version.

## Find and read

`artifact_find` {text}, then `artifact_read` {id}. A long page answers its outline: ask for the `section` you need. Ask for its `source`, from 0, only when the text is not enough, and don't read back what you just published.
