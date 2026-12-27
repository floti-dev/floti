# Floti design system - "Quiet"

Every surface in Floti follows this system, and this file is the authority on
it. If a change cannot be expressed in these tokens and rules, the change is
wrong or this file needs a deliberate amendment - not a one-off exception.

What a surface looks like comes down to five rules:

- **One plane.** The panes, the sidebar and the bars stand on the canvas,
  parted by one line. Nothing has a box round it.
- **At rest a control is only its label or its icon.** A fill says main,
  chosen, held or under the pointer. No button has an outline.
- **One main action in view**, filled in the text colour.
- **What floats is drawn apart**: a menu, a tooltip, a toast and a dialog have
  one line, round corners and the shadow, and nothing else has a shadow.
- **The accent marks and never floods.** Colour is left to status.

The shell is a rail of destinations, a sidebar that is projects with their
sessions nested, and panes split any way across the rest, each with its own
strip of one-line tabs (§5b).

Components only ever use the semantic utilities (`bg-surface`, `bg-fill`,
`text-fg-muted`, `rounded-well`, ...), exposed to Tailwind via `@theme inline`
in `packages/ui/src/styles/theme.css`, and the shared controls of §4. No raw hex
values in components, with one deliberate exception noted under "Foreign-ground
islands". A theme's colour drawn *as data* - the Appearance pane's swatches - is
not a raw hex: it is a value core parsed and re-spelled, set as an inline style.

## 1. Themes

A theme is twenty-seven colour roles and nothing else: nineteen for grounds,
edges, text, accent and status, and the eight hues of the categorical palette. Same roles in every theme,
so every component maps 1:1 whichever is on screen. Themes are **data**, not
CSS: the four built-ins are `BUILTIN_THEMES` in `core/theme/themes.ts`, a
user's are JSON files, and the renderer paints the one on screen onto `<html>`
as `--floti-*` custom properties before React's first frame. `theme.css`
declares no palette at all; a second copy of the default there would be the
copy that drifts.

| Role            | Token / utility     | Nocturne (dark)        | Graphite (dark)        | Black (dark)           | Daylight (light)       |
| --------------- | ------------------- | ---------------------- | ---------------------- | ---------------------- | ---------------------- |
| canvas          | `bg`                | `#12131F`              | `#25282E`              | `#0B0B0B`              | `#E6E8EE`              |
| sheet           | `surface`           | `#1A1C2B`              | `#1C1F24`              | `#181818`              | `#FFFFFF`              |
| raised          | `surface-raised`    | `#202233`              | `#2A2E35`              | `#222222`              | `#F4F5F8`              |
| sunken          | `surface-sunken`    | `#0D0E17`              | `#16181C`              | `#101010`              | `#EEF0F4`              |
| hover           | `hover`             | `#242639`              | `#272A30`              | `#242424`              | `#ECEEF3`              |
| active          | `active`            | `#2B2D44`              | `#30343C`              | `#2E2E2E`              | `#E3E5EE`              |
| border          | `border`            | `rgb(233 233 237/.08)` | `rgb(255 255 255/.08)` | `rgb(255 255 255/.08)` | `rgb(22 24 38/.10)`    |
| border-strong   | `border-strong`     | `rgb(233 233 237/.16)` | `rgb(255 255 255/.15)` | `rgb(255 255 255/.16)` | `rgb(22 24 38/.18)`    |
| fg              | `fg`                | `#E9E9ED`              | `#E3E5E9`              | `#F1F1F1`              | `#1D1F2E`              |
| muted           | `fg-muted`          | `#9397AB`              | `#A0A6B0`              | `#A8A8A8`              | `#555A69`              |
| subtle          | `fg-subtle`         | `#75798C`              | `#767C87`              | `#8A8A8A`              | `#6F7383`              |
| accent          | `accent`            | `#9184D9`              | `#6CA6F5`              | `#EBEBEB`              | `#6F61C4`              |
| accent-fg       | `accent-fg`         | `#12131F`              | `#16181C`              | `#101010`              | `#FFFFFF`              |
| accent-soft     | `accent-soft`       | 14% accent             | 15% accent             | 13% accent             | 10% accent             |
| accent-soft-hover | `accent-soft-hover` | 26% accent           | 27% accent             | 22% accent             | 20% accent             |
| accent-text     | `accent-text`       | `#D2CEFD`              | `#BBD7FF`              | `#FFFFFF`              | `#5A4DA8`              |
| ok / warn / bad | `success` etc.      | `#8FBF7F` `#D9B36C` `#D97C76` | `#85C28B` `#E3B262` `#E57A7C` | `#74CF97` `#F3B64E` `#F77F6F` | `#2F7A43` `#9A6B12` `#C03B38` |
| palette blue    | `hue-blue`          | `#6FA7EE`              | `#7DAFF0`              | `#76B0F3`              | `#1669C4`              |
| palette teal    | `hue-teal`          | `#4EBCB6`              | `#64C2BC`              | `#57C4BD`              | `#0E7571`              |
| palette green   | `hue-green`         | `#72B875`              | `#80BF82`              | `#77C981`              | `#227A2D`              |
| palette amber   | `hue-amber`         | `#DFB459`              | `#E4BD6D`              | `#E6BA5A`              | `#876409`              |
| palette orange  | `hue-orange`        | `#F19560`              | `#F4A171`              | `#F49963`              | `#AB4F04`              |
| palette red     | `hue-red`           | `#E27A78`              | `#E58683`              | `#ED807E`              | `#C1313C`              |
| palette pink    | `hue-pink`          | `#E185BA`              | `#E491C0`              | `#E88CBC`              | `#B03C86`              |
| palette violet  | `hue-violet`        | `#B191EA`              | `#B89BEB`              | `#B896EB`              | `#7F51C1`              |

The values are the source's; this table is for reading, and
`core/theme/theme.test.ts` is what holds every built-in to its floors - body and
muted text at 4.5:1 on every ground they sit on, the accent at 3:1 as a mark
and 4.5:1 as `accent-text`, each palette hue at 4.5:1 on the surface, the raised
ground and its own tag tint, and every two hues of a theme at least
`PALETTE_MIN_DISTANCE` apart in OKLab.

- **Black** is the default, on a computer and on the phone. Every ground is an
  equal grey and the accent is nearly white, so colour is left to status and the
  palette. Its id is `floti-black`: a built-in added to the first three starts
  with `floti-`, so that it takes no person's own theme file, whose id is its
  name.
- **Nocturne** is a blue-violet dark, and the base of a dark theme file that
  extends nothing.
- **Graphite** inverts the elevation: the canvas is *lighter* than `surface`. A
  component that assumes a sheet is lighter than the plane is wrong in Graphite
  and nowhere else, which is why a UI change is looked at in Graphite too.
- **Daylight** is the light one: a grey canvas with white sheets over it.

Words stand on the canvas, which a theme file is not checked for, so
`resolveTheme` passes every theme through `fitWords`: each word role moves toward
`fg` until it holds 4.5:1 on the canvas, the surface and the raised ground.
`fitMark` does the same at 3:1 for a colour that is not the theme's, such as an
agent's mark. `terminalLook` says what a terminal is drawn with (§6).

### Fills

A fill is a share of the theme's own colours, so it is seen on every ground of
every theme. The shares are written in `theme.css` and nowhere else.

| Utility | Is | For |
|---|---|---|
| `bg-fill-faint` | 5.5% `fg` | what is under the pointer and has no fill at rest; a disabled button |
| `bg-fill` | 8.5% `fg` | an ordinary button; a press on what has no fill; the row the keys are on |
| `bg-fill-strong` | 15% `fg` | an ordinary button under the pointer; the track of a switch that is off |
| `bg-fill-pressed` | 22% `fg` | a press on an ordinary button |
| `bg-chosen`, `bg-chosen-hover` | `accent-soft`, `accent-soft-hover` | the chosen row, tab or segment, and it under the pointer |
| `bg-main`, `bg-main-pressed` | `fg`, 82% `fg`, lettered `text-on-main` | the one main action |
| `bg-surface` | the ground of whatever this is in | a page, a dialog's body: the plane, the sheet or the popup |
| `bg-surface-sunken` | a field on that ground | 5.5% `fg` on the plane, `surface-sunken` on a sheet and a popup |
| `bg-diff-added`, `bg-diff-removed` | 11% `success`, 11% `danger` | the lines of a diff |

`bg-hover` and `bg-active` are `fill-faint` and `fill`. The theme's own `hover`,
`active` and `border-strong` are what a plugin's page is given.

Letters are `text-fg`; `text-fg-muted` for what is secondary; `text-fg-subtle`
for a time, a count or a hint, and never on a fill, where it is `text-fg-muted`;
`text-soft` (82% `fg`) for code; `text-off` (38% `fg`) for what is disabled.
A link, and the letters a search matched, are `text-accent-text`.

**The accent marks and never floods.** It is the track of a switch that is on, a
ticked checkbox, the tick in a menu, the line round a field being written in, the
focus ring, the text cursor and a drop preview's edge. Area fills come only from
`accent-soft`. `accent-fg` is what stands on a solid accent, the knob and the
check, and nothing else.

**Two slots and a switch.** The setting is not one theme. `themeDark` and
`themeLight` each name a theme, and `theme` (`system` / `dark` / `light`) says
which slot is on screen - whichever Windows is in, or one always. That is what
lets "Follow Windows" mean something with more than one theme of a kind, and it
is why the title bar's three-way toggle needs no change. `.dark` on `<html>`
says the *theme on screen* is dark; it is not a statement about Windows.

**A chosen accent is a hue, not a value.** `accentColor` overrides the theme's
accent, and `deriveAccent` fits it to the theme: the nearest value that holds
3:1 for marks and 4.5:1 for `accent-text` against that theme's island, with the
tints at the theme's own alphas. One swatch is therefore a different hex on
Nocturne and on Daylight, by design.

**User themes** are `*.json` in `~/.config/floti/themes` (beside the exe for a
portable build), watched while the app runs - a save repaints the window. A
file names its `kind` (or `extends` a built-in) and only the colours it
changes; the rest come from the built-in it extends, Nocturne or Daylight
unless it says another. Grounds and text must be
opaque - `bg` and `fg-muted` are also the colours Windows paints the title-bar
buttons with, which takes no alpha - and only the two borders and two accent
tints may be translucent; the palette hues are opaque like the text. A wrong
value falls back by itself and is named in
the Appearance pane; a file that cannot be read as a theme is skipped and named
there too. A slot naming a theme that is gone shows the built-in of its kind.

### The categorical palette

Eight hues - `hue-blue`, `hue-teal`, `hue-green`, `hue-amber`, `hue-orange`,
`hue-red`, `hue-pink`, `hue-violet` - for telling apart **things of one kind
that have no order and no status**: projects, tags, the series of a chart. A
plugin's project colour is one of them; a note's tag is one of them.

- **Never status, selection or emphasis.** Status is `success`, `warn` and
  `danger`; selection and emphasis are the accent. A green project is not a
  healthy one, and a red tag is not an error. If the colour would mean
  something, it is not a palette colour. The one exception is the ring of a
  session that waits on work of its own (§5, "The session's state").
- **Named, never a value.** A thing stores the name (`"blue"`) and is drawn
  through the token - `text-hue-blue` in a component, `data-hue="blue"` or
  `var(--floti-hue-blue)` in a plugin - so it is the right shade in every theme
  and in every theme a user writes. A stored hex is a colour that is right in
  one theme.
- **Never floods.** Like the accent, a hue is text, a 6px dot, a 2px mark or a
  tint behind its own text (a palette tag); never a filled pane, row or card.
- **Never the only cue.** Two items a hue tells apart also differ in their
  name or label, so the difference survives colour blindness, a greyscale
  screenshot and a theme where two hues sit near each other.

One shade per hue per theme serves as a mark and as text, like the status
colours. Where Floti assigns a hue itself it is from the thing's own text
(`hueForText` in core), so the same tag is the same colour in every note, pane
and run, and different tags spread across all eight.

**Native chrome follows the theme.** The window's own background (what Chromium
shows before the first paint) and the Window Controls Overlay are repainted
from the same resolved theme on every change (`main/chrome.ts`).

## 2. Type

Geist for the interface and Geist Mono for machine data, both bundled
(`packages/ui/src/fonts`) and served to plugin pages. Behind them stand the
system's own. The terminal keeps `'Cascadia Mono', 'SF Mono', Menlo, Consolas,
ui-monospace, monospace`, or the font the user chose. Numerals are tabular
wherever a number can change.

One utility sets size, line, weight and spacing together:

| Utility | Is | For |
|---|---|---|
| `text-page` | 17 / 600 | the title of a page |
| `text-title` | 15 / 600 | the title of a dialog |
| `text-heading` | 13.5 / 600 | a section of a page, the sidebar's header |
| `text-strong` | 13.5 / 500 | the name of a thing: a session, a toast, an empty state |
| `text-body` | 13 / 400 | body text, a row, a menu item |
| `text-control` | 13 / 500 | a button, a segment |
| `text-secondary` | 12.5 / 400 | a row's second line, a hint, a tooltip |
| `text-label` | 12.5 / 500 | the label over a field, a group's name in a list |
| `text-meta` | 12 / 400 | a time, a count, the smallest text |
| `text-code` | 12.5 / 400, line 20 | code, a diff, a path in a field; with `font-mono` |

Only a title or a heading is heavier than 500, and nothing is in capitals.
Hierarchy is size, tone and space.

Mono is not decoration: if a value is machine data (a path, a branch, a hash,
a size, a duration, a command), it is mono. If it is a name or a sentence, it
is Geist.

## 3. The plane

The window paints the canvas, and the title bar, the rail, the sidebar, the panes
and the status bar stand on it. One line in `border` parts each from the next:
the sidebar has one on its right, a divider between panes is one, and a header
has one under it. A line is never drawn twice, and nothing has one on all four
sides unless it floats.

**A page draws no box.** The pane it sits in has its place already, so every page
(a conversation, settings, a project, the browser) is drawn on the plane, edge to
edge. Its bar is a row under the tab strip with no line of its own; a list beside
its detail is split by the list's right edge; a long page such as Settings is
sections, each with its heading, set apart by space or by an `.island-rule`. A
filled block stays for what is a thing in itself - a theme to pick, a notice -
never as the way a page groups its parts. `lib/page.ts` holds the bar and the
list edge.

**The panes may stand apart.** With `Space between panes` above 0 the sidebar and
each pane take a line round them and corners, with canvas between. `<html>` says
which in `data-panes`, and a component draws the difference with the `joined:` and
`apart:` variants. Everything inside a pane is the same in both.

**What floats** is a sheet or a popup, and each is one utility:

- `sheet` - a dialog or a palette: `surface`, one line, corners of 18, the shadow,
  over a scrim of 60% black.
- `popup` - a menu, a tooltip, a toast, a select's open list: `surface-raised`, one
  line, corners of 14, the shadow. In the browser's menu layer, which is no larger
  than the menu, it has no shadow (`LAYER_FRAME`).

Both set the ground for whatever is in them, so `bg-surface` and a field are right
there without being told.

### Shape

Three settings, all custom properties on `<html>` that `applyShape` writes, so
every gutter, corner and dense row in the app moves with them and nothing has
to be told:

- **Gap** (`paneGap`, 0-12px, default **0**) - `--floti-gap`, the
  `gutter` spacing token. A divider keeps an 8px hit target through a `::before`
  whatever the gap is.
- **Corner radius** (`cornerRadius`, 0-8px, default **8**) - `--floti-radius`.
  It is one knob, and every corner is a share of it, so that at 0 all are square:

  | Utility | Share | At 8 | For |
  |---|---|---|---|
  | `rounded-mark` | 0.5 | 4 | a checkbox |
  | `rounded-small` | 0.75 | 6 | the smallest button, inside a row |
  | `rounded-raised` | 1 | 8 | a small button, a line of a tree, a menu item |
  | `rounded-well` | 1.125 | 9 | a button, a segment, an icon button |
  | `rounded-field` | 1.25 | 10 | a field, a session's row, a notice in a page |
  | `rounded-popup` | 1.75 | 14 | `popup` |
  | `rounded-sheet` | 2.25 | 18 | `sheet` |
  | `rounded-island` | 1.25, and 0 with no gap | 0 | a pane and the sidebar |

  Tailwind's own `rounded` and `rounded-xs` to `rounded-xl` are folded onto the
  same shares. `rounded-full` is for a mark, a swatch and a switch.

  A literal radius (`rounded-[5px]`) is a corner the setting cannot reach and
  is not used.

  The window's own corner is Windows 11's to draw, and DWM offers square, 4px
  and 8px and nothing between. Floti asks for 4px (`main/corners.ts`), and it does
  not follow the setting. The window's
  1px edge is the theme's `border` composited over `bg` (`main/chrome.ts`), so
  it is a hairline like every other rather than the OS accent colour.
- **Density** (`comfortable` / `compact`) - `--floti-row-y` (a list row's
  vertical padding, `py-row`: 6px / 3px), `--floti-line` (one line of the
  sidebar tree, `h-line`: 30px / 26px) and `--floti-strip` (a pane's header, with
  its tabs in it, `h-strip`: 44px / 36px). Text size and controls' own padding never change
  with it; density is how tightly the repeated things pack, not a zoom.

**One shadow**, `--floti-shadow`, on what floats. Nothing on the plane has one.

**`Overlay` is the one owner of that treatment.** The scrim, the centring, the
z-index, the sheet, and Escape-to-dismiss all live in
`packages/ui/src/components/Overlay.tsx`, and every dialog routes through it -
a call site says how wide its sheet is, and a palette says `align="top"`,
and nothing else. This is the only
place in `packages/ui` or the renderer allowed to write `fixed inset-0`;
**`no-raw-overlay`** in `eslint.config.js` refuses it everywhere else, and
exempts that one file by name.

It is a rule the linter holds because it is a rule that gets forgotten. The
four dialogs each had their own copy of the backdrop, so nothing in the app
knew a dialog was open - and the integrated browser pane is a
`WebContentsView`, a native view that paints above all renderer DOM and has to
get out of the way while one is. `Overlay` records that in `lib/overlay.ts`,
which anything can subscribe to (`useOverlayOpen`, `subscribeOverlay`); the
alternative was a fifth dialog, written a year from now, that nobody
remembered to tell.

A toast is not a modal. The launch toast has no scrim and does not acquire one
to satisfy this mechanism.

**Floti draws its own dialogs, including the ones the main process asks for.**
A `dialog.showMessageBox` is a Win32 window - system typeface, system ground,
a blue circled "i" - and nothing in this document can reach it. Where main owns
the question but the user owns the answer, main pushes the question to the
renderer and waits (`session:confirm`). The native box stays as the fallback
for when there is no window to ask, because a Floti that cannot be quit is worse
than an unbranded dialog. A destructive confirmation focuses **Cancel**, and
its accepting button is the danger button. A
confirmation whose answer ends nothing (a host restart that hands every
session over) still focuses **Cancel**, and its accepting button is the
main button. The
**Cancel** button takes its focus ring on plain `:focus` rather than the global
`:focus-visible`: focus is placed there by script when the dialog opens,
Chromium does not count that as visible focus, and a default action nothing
marks is a default action nobody can see.

## 4. Controls

**Affordance.** Two things are true of every control here, and neither is a
call site's to remember:

- It takes the **pointer cursor**. `body { cursor: default }` still holds - over
  prose, over a pane, over the canvas, this is desktop chrome and the arrow is
  the resting state - but the controls are lifted out of it by a `:where(...)`
  rule in `theme.css` keyed on what a thing *is*: a button, a link, a select, a
  summary, a checkbox and its label. Disabled ones keep the arrow. This reverses
  the older rule, which was that nothing had a pointer at all.
- It **changes appearance under the pointer**: it takes a fill, or the next one
  up if it has one. A field takes a line.

Tailwind v4 gates `hover:` behind `@media (hover: hover)`, and on a machine
reporting no fine pointer that killed **every** hover state in the app at once,
silently, with the tokens resolving and the classes present. `theme.css`
overrides the gate; keep it.

**Which component.** All are exported from `@floti/ui`. A view draws one of these
rather than its own; where it must draw its own element, the class in brackets is
the same look.

| Control | Component | When |
|---|---|---|
| Main button | `Button kind="main"` | the one thing to do here; at most one in view |
| Ordinary button | `Button` (`buttonClass`) | any other action that stands on its own |
| Quiet button | `Button kind="quiet"` | an action in a bar or beside others; only its label at rest |
| Danger button | `Button kind="danger"` | what cannot be taken back, and only in the dialog or place that does it |
| Danger in a row | `Button kind="quiet-danger"` | Stop, Remove: no fill at rest |
| Small button | `size="sm"`, `size="xs"` | `sm` in a list or a toast; `xs` in a bar and in a header over a terminal |
| Icon button | `IconButton` (`iconButtonClass`) | an action with an icon everybody knows; `md` in a header, `sm` in a strip, `row` in a row or a bar, `xs` in a tree, `tab` to close a tab; `aria-pressed` for a toggle, `open` while its menu is up |
| Choice of two to four | `Segmented` (`SEGMENT_ON`, `SEGMENT_OFF`) | all the answers fit side by side |
| Choice of more | `Select` in Settings, `Picker` elsewhere, `Menu` where the list leaves its pane | one of a list |
| On or off, at once | `Switch` | a setting that takes effect as it is pressed |
| On or off, with others | `Checkbox`, `CheckRow` | a set of ticks, or an answer sent with a form |
| A line of text | `TextInput` in a `Field` (`FIELD`, `FIELD_LABEL`) | with its label over it, and its hint or error under it |
| Find or filter | `Search` | the glass, the words, a count, the cross that empties it |
| A small number | `Stepper`; `NumberField` for a large one | |
| A row that opens or chooses | `ListRow` (`rowClass`) | `list` for a session or a result, `line` in a tree, `menu` in a popup; `rowFill` gives the fills alone, to a row that lays itself out |
| The name of a group of rows | `SectionLabel` | with its count, and an arrow where it folds |
| One fact about what is under it | `NoticeBar` | across the top of the window or a pane, with what to do about it |
| A session's state | `StateMark` | wherever a session is named (§5, "The session's state") |
| A host's connection | `HostMark` | beside the host's name |
| A menu | `Menu` | commands, or a choice, from a control or a right-click |
| A few words about a control | `title`; `Tooltip` | `Tooltip` where there is a shortcut or a second line to draw |
| A dialog | `Overlay` with `DialogHeader`, `DialogFooter`, `DialogProblem` | a question, a form |
| Nothing to show | `EmptyState` | a page or a list with nothing in it |

- **Button**: 30 high, 13 / 500, corners `rounded-well`; small, 28 and
  `rounded-raised`, or 24 and `rounded-small`. A fill and no outline: main has `main`, ordinary and danger
  `fill`, the two quiet ones none. Danger is lettered in `danger`. Disabled is `fill-faint`
  with `text-off`, whichever it was.
- **Icon button**: 32, 28, 24, 20 or 18 square, its icon 16 in the two largest, 14 in 24, 12 below,
  `fg-muted` and `fg` under the pointer.
- **Icons** are one set (`icons.tsx`), a line of 1.5px with round ends at every
  size they are drawn from 14 up.
- **Field**: a fill and no outline, 34 high, 30 in a row of settings, corners
  `rounded-field`. Under the pointer it takes a line in `border`, written in a line
  of 1.5 in the accent, and refused one in `danger`. That line *is* the focus
  indicator, so a field takes **no** offset ring. Everywhere else the ring is 2px
  accent at 2px offset (global `:focus-visible`).

  Its fill never changes under the pointer: a select's dropped-open list may be
  the platform's, which reads the control's own `background-color`.
- **Segmented control**: 32 high, a segment 28. Only the chosen one has a fill, and
  nothing goes round the set; `size="sm"` is 24, for a bar. One stop for Tab, and the arrows choose.
- **Select**: a native `<select>` in the field's shape, with
  `appearance-none` and the app's own `CaretIcon` rotated 90°. Native and not
  a listbox of our own so that a driver can set it through
  `HTMLSelectElement.prototype.value`, which a div cannot be. **The platform
  arrow is always replaced**: Chromium draws a heavy chevron in its own colour
  that reads as a control borrowed from another program, which is most obvious
  on a foreign-ground island where nothing else is system-drawn.

  **Its open list is the menu recipe, drawn by CSS.** Every select is
  `appearance: base-select` (`theme.css`, unlayered so it outranks
  `appearance-none`), which hands the dropped-open list to the page while
  keeping the keyboard, type-ahead and the form value native. Before it, the
  list was an OS window that only the control's own fill reached: Chromium
  painted it white with the page's light text on the rows, and the highlighted
  row in the Windows selection colour. Now it is `surface-raised` behind a
  `border` edge, rows `fill` under the pointer and `accent-soft` for the
  chosen one, no tick. An option may be two lines, its name over a 12px
  `fg-muted` line saying what it is (the Role picker's roles): the closed
  control shows the name alone, from the option's `label`. A disabled option
  says why on that second line, and an `<hr>` sets apart a group, such as the
  role files that cannot be loaded, whose second line is `danger`. The list is DOM in the top layer, so it no longer paints
  over a browser tab's native view - which is fine for a select inside a pane,
  whose list opens in that pane, and is why the Files view's project picker,
  whose list crosses the sidebar's edge, is a `Menu` instead (below).
- **Menu** (`Menu.tsx`): a list that drops from a control or opens at the
  pointer - the Files view's project picker, the rail's right-click, a pane's
  `+`. A `popup` with 6px of padding; rows 32px, `text-body`, `fill` under the
  pointer or the keys, a tick column only where something is ticked. Arrows, Home and End,
  type-ahead, Enter, Escape; focus moves in once it is placed and goes back to
  the control that opened it. **It is an overlay while open** (`lib/overlay.ts`),
  so a browser tab's native view stands down for it as it does for a dialog -
  leaving a still of the page where it was, so the menu opens over the page
  rather than over a hole - and it is portalled to the body and kept 8px inside the window, so neither
  the sidebar's clip nor the window's edge cuts it off. The browser bar's own
  menus (More, Share) are the exception: drawn in the browser's menu layer,
  over the live page, with the same recipe and placement and no still
  ([ARCHITECTURE.md](ARCHITECTURE.md#browser-pane)).
- **Stepper**: − and + buttons either side of
  a tabular mono readout. For a small bounded integer someone nudges while
  watching the result - a terminal's point size, not a scrollback of 25,000.
  It cannot produce a value out of range, so the control and the validator
  never have to disagree.
- **Checkbox**: solid accent with an `accent-fg` check; unchecked is a 1.5px
  `fg-subtle` outline.
- **Switch**: 34 by 20. On, the track is the accent and the knob `accent-fg`; off,
  `fill-strong` and `fg-muted`.
- **Tags and counts** are text in `fg-subtle` with no pill; a tone carries what
  they say (see `Chip`). An agent's tag is `AgentTag`, `text-off` once the agent is
  gone.
- **Section label** (`SectionLabel`): `text-label` in `fg-muted`, its count in
  `fg-subtle`, never in capitals.
- **Notice bar** (`NoticeBar`): 36 high, a mark, the words on one line, one action
  and a cross. A line below it and no ground of its own.
- **Palette tag**: a pill in a palette hue - the hue's tint
  behind the hue's text, no border (`paletteTagClass` in `ui/lib/hues.ts`:
  10% on a light theme, 14% on a dark one, the weights the floors are measured
  at). A note's frontmatter tags are palette tags, each in the hue of its text.
- **State chip**: one word saying what something *is* rather than what it has, in
  the tone of its state, with its mark before it where it has one. Never a solid
  badge: a state is not the loudest fact about the thing it describes.

## 4b. Words

The text of the app, in every label, description, dialog, error and empty
screen. What agents read is written for them and is not held to this.

- **A label is the thing's plain name**, the same everywhere: "Relay", not
  "Your own relay"; "Update host" in Settings, the sidebar and the Sessions
  page.
- **No description where the label is enough.** "Resume sessions after a crash
  without asking" has none.
- **A description says the one thing needed to choose**, in one short
  sentence: "Off, sessions can open every site the browser can."
- **A subheader never repeats its header.** The Tools group has no line saying
  it holds tools.
- **While something is being done, the text is only the step**: "Loading
  sessions…", "Reconnecting to build-box…".
- **What will happen anyway is not said.** "Version 2.9 cannot keep these
  sessions running." ends there, without what Floti offers afterwards.
- **What an action does to something else is not said on the page.** Where the
  action already has a confirmation dialog, it may be said there: Stop host's
  says it ends sessions started from any device. A dialog is never added to
  hold a text.
- **A full sentence stays where a wrong choice loses work, ends sessions or
  widens what agents or others can reach**: "Programs run with your account’s
  permissions on this PC."
- **An error says what went wrong and what to do, in the user's terms**:
  "Floti could not find Codex. Install it, or locate it."
- **An empty screen has a title**, and a sentence only when it says what to do:
  "No pages open".
- **No reassurance, metaphor, "X, not Y", lists of three for rhythm or em
  dashes.** "Nothing is lost" is left out; where work is at risk, the text says
  what is lost.

## 5. Patterns

- **List rows**: two lines - name above, machine data below, counts pinned
  right. The chosen one has the chosen fill and no other mark; under the pointer
  a row has `fill-faint`. `ListRow` draws it.

  **A row has no third line.** Everything that wanted one has been a fact
  *about* the row, which belongs on the pane it opens.

  **A row carries no buttons: the row itself is the action.** Everything else
  about the thing on it is inside it, one click away, on a pane with room to say
  it. It is the rule for every list here. A row with three glyphs down its right
  edge is a row whose own click target is a guess, and it puts the rare actions
  in front of the common one.

  **The exception is a control that changes which list the row is in**, and it
  is an exception rather than a loophole because such a control is not one of
  the row's actions at all - it is an action on the *list*, and the row is
  simply where the user is pointing when they decide. Two of them exist: a
  profile's pin, and a project's. Both wear the same rules:

  - **Hidden at rest, revealed by `group-hover` on the row** (and by
    `focus-visible`, so it is reachable from the keyboard). A tree of a dozen
    rows still reads as a column of names.
  - **Revealed by opacity, never by mounting.** A control that only exists in
    the DOM under the pointer is one no keyboard reaches.
  - **Nothing on the row moves when it appears.** In a two-line list the row
    holds a gutter open for it. In the sidebar tree, where a project is one
    line, the controls take the place of the branch at the right end while the
    pointer is on the row - a swap in one slot rather than a push - and the
    name never shifts.
  - It carries **no `title`**; the row's own tooltip is the only one.
    `aria-label` says what it does.

  **The tree's project rows carry one more: a terminal, start a session here**, under
  the same three rules and beside the star. It is the exception the overhaul
  was for rather than a crack in the rule: the tree is sessions first, starting
  one is the commonest thing anybody does in it, and making it a page and a
  button away - the project's page, then its Start - put the common
  action behind the rare one. The row's own click still opens the page.
- **Program marks**: a session names the program it runs on by that program's brand
  mark (`BackendIcon`), never by a word: on its tab before the state dot, on
  its rows in the tree, the sessions pane and History, and on every launcher's
  choice of program. The marks are one colour, filled with `currentColor` like
  every icon, so a theme's text token colours them and their shapes alone tell
  them apart; no brand colour is drawn. A program with no mark gets the generic
  agent icon.
- **Source pills**: a list that draws rows from more than one place carries the
  place on the row, as a hairline `border-strong` pill at the head of the second
  line. This is the one outlined pill allowed at row density, and it earns the
  exception by not being one of the row's facts: everything else on that line is
  *about* the thing on the row, and this says which list it came out of. It
  appears only where the rows have been flattened out of their groups; under a
  heading that already names the source it would be the heading said twice.
- **Diff rows**: two line-number gutters, a sign column, then the line. The left
  gutter is where a line was and the right is where it is, so an added line has
  no left number and a removed one has no right. The row carries the tone as an
  8% tint (`bg-success/[.08]`, `bg-danger/[.08]`) and the sign carries it as
  text; context rows have no tint at all and sit at `fg-muted`, so the eye counts
  the tinted ones. Gutters and signs are `select-none` - a copied diff has to
  come out as code. Hunk headers sit on `bg-surface-sunken` with the text
  starting at the line column, which is what makes them read as a break in the
  file rather than as another line of it. Lines **wrap**; a horizontal scrollbar
  per file turns reading a diff into operating one.
- **Pane tabs**: one line each, in the strip across the pane's top, with no line
  under the strip. A tab is 28px high, `rounded-well`, `text-label`: a
  state mark or a kind icon, the title, and a close button that shows on the
  front tab (at 60%) and on hover. The front tab of the **focused** pane has
  the chosen fill; the front tab of every other pane has `fill-faint`; the
  rest are only their names in `fg-muted`, with `fill-faint` under the pointer.
  So with several panes on screen, which one the keyboard means is visible
  without reading.

  One word may follow the title, muted (`badge`): the session that opened a
  browser tab, because a tab Claude opened and one you opened are otherwise
  identical in the strip - or "shared", for a page of yours a session may
  drive. The page itself says which session can drive it in a
  notice bar above it, with "Stop sharing"
  when the user shared it. A child session's tab (started by another session)
  carries the same word: the name of the session that started it, which also
  ends the tab's accessible name ("reviewer, working, started by
  api-refactor"), because the badge is drawn and not read. A command
  child's tab has the 12px terminal glyph in place of the mark, in the family
  header's tones (`commandTone`), and says "working 40%", "running", "exited <code>" or "stopped" to a
  screen reader. A terminal's tab has that glyph while its program reports, and
  its own icon otherwise. A strip with no tabs and no actions is **not drawn**.
- **The crumb row**: under a session's tab, 28px of mono `fg-subtle` naming
  where it is - project `›` branch `·` profile - and, at the right in Inter,
  what it is doing and for how long, in its state's tone ("Working · 4m" in
  `success`, "Needs you · 2m" in `warn`, "Waiting · 5m" and "Idle · 1m" in `fg-subtle`). It is the branch's home now that
  tabs are one line: two sessions on one project are told apart here, with the
  room to say the branch in full. A page's tab has no crumb - the page's own
  header names what it is about. A child's own tab (started by another
  session with the host's agent tools) begins its crumb, before the place, with
  its tag and a `for <parent>` link: the tag of a command child reads
  "command", an agent child's names its agent, both in `fg-subtle` with no
  pill, and a child started as no agent has no tag. The link is `text-meta` in
  `fg-muted`, `fg` and underlined on hover, with the page's focus ring;
  pressing it brings the parent's tab forward or opens one. Where the window
  does not list the parent, "for <parent>" is plain text, not a button. A
  parent shown alone, with no room for its family view, also carries its
  children as chips here (below, "A parent shown alone has its children in its
  crumb").
- **The session's state.** A session tab carries a 12px mark (`StateMark`) in
  place of a kind icon, and it says two different kinds of thing: what Floti knows about
  the process, and what the session says about itself. Claude Code publishes its
  own status for every live session, and putting it on the tab is the difference
  between a strip of six tabs and a strip that says which one is waiting on you.
  A session whose backend keeps no such record says the same things through the
  OSC 7501 reports its program writes: working is `busy`, idle and done are
  `idle`, blocked is `waiting` (its hint naming a permission prompt, a question
  or a sign-in), and error is `error`.

  | state | called | mark | tone | what it is |
  | --- | --- | --- | --- | --- |
  | `busy` | Working | open ring | `success` | the model is working |
  | `waiting` | Needs you | filled disc | `warn` | blocked on you - a permission prompt, a dialog |
  | `pending` | Waiting | open ring | `hue-blue` | handed back, and something it started still runs |
  | `idle` | Idle | thin ring | `fg-subtle` | done: handed back, nothing running |
  | `running` | Running | thin ring | `fg-subtle` | alive, and not saying anything |
  | `ended` | Ended | tick | `fg-muted` | exited cleanly |
  | `failed` | Exited, with its code | cross | `danger` | exited with a code |
  | `error` | Error | cross | `danger` | running, and its program reports an error |
  | `lost` | Lost | thin ring | `warn` | its host cannot be reached |
  | not known | Unknown | dotted ring | `fg-subtle` | the window cannot tell |

  **A command and a terminal show what their program reports** over OSC 7501,
  and have no mark of their own for it: the terminal glyph takes the state's
  tone (`commandTone`), and the state's word stands beside it, "working 40%"
  where the program says how far it is, "needs you", "idle" or "error". One
  that reports nothing says "running" for a command and nothing for a terminal.
  Once a command ended its exit is all it says, and a terminal's report goes
  with the program that made it. Either is counted under the state it reports
  wherever sessions are, and neither raises a toast or a notification. The rule
  is `reportedWord` in core on both clients; the desktop reads a command through
  `commandState` in core, the phone through its own `doingOf`.

  **`failed` is a crash**: the program exited by itself with a code other than 0.
  One that a person, its parent or Floti stopped is `ended`, whatever its code.
  The rule is `isCrash` in core, for the desktop and the phone.

  **The bar of an ended session** says how it ended, with Resume beside Close
  tab where it has a conversation. Resume brings that back in the same tab, in
  its place among the panes. A refusal takes the place of how long it ran, in
  `danger`. "Sized for another device" goes when the session ends.

  **`pending` is a session that goes on by itself.** Its agent says a background
  task runs (`shell`), or a session or command it started, at any depth, runs,
  works, is pending itself or needs you. An idle child keeps nobody waiting.
  Working, needing you and an error win over it. The rule is `pendingSessions`
  in core, by who started whom in the host's list, whatever is open here, and
  the phone uses the same one. It says "Waiting" and for how long, in the tone
  idle's words have, and never on what; only its ring is blue.

  The marks differ in shape as well as in colour, so that colour is never all
  that says it, and they do not move. `SESSION_STATE_DOT` is as much of a mark as
  one element's own box can draw.

  `error` and `failed` share `danger` because both are something gone wrong, and
  differ in what the session still is: `failed` has exited with a code and is
  over, `error` is still running and may recover. The row says "error" against
  "failed", and the crumb says "Error · <the program's message>" against
  "Exited <code>". Only a program's own report says `error`; Claude Code's
  records never do.

  Four decisions in that table are deliberate.

  **`waiting` is the only filled mark.** It takes `warn`, the attention tone, and
  is the one state a person needs to be pulled back to. It outranks nothing and is
  outranked by nothing - a session either is blocked on you or is not.

  **An open ring says something runs**: the session itself in `success`, or in
  `hue-blue` only what it started. "Done" and "something of it still runs" are two
  answers to one question - can I close this tab - so `pending` has a colour of
  its own and not another grey, and must never read as more urgent than `waiting`.

  **`running` and `idle` paint identically, on purpose.** `running` is the state
  for a session that is alive and is saying nothing - the first second of every
  session, a status this build does not recognise, a registry that could not be
  read. All three are "Floti has nothing to add", so a renamed status in a future
  CLI degrades to a session at rest rather than to a guess - the rule every figure
  Floti shows follows: paint nothing rather than a wrong answer.

  The session's own sentence for *why* it is waiting goes in the tab's hover
  hint and never on the tab. It is the CLI's string, carried verbatim, and a
  pill is already spoken for by a title.

  **The mark is painted in three places** - the tab, the sidebar tree's session
  rows and the sessions pane's rows - so the tones live in
  `ui/src/lib/sessionstate.ts` rather than in any one of them. Same rule
  `ROW_SELECTED` and `SEGMENT_ON` follow: the surfaces legitimately differ in
  geometry, and what must not differ is the tone.

  **`waiting` is said at the scale of the window too.** A pane holding a session
  that is waiting on you takes a `warn/45` edge instead of its hairline, the
  rail's Sessions icon wears an 8px `warn` disc, and the status bar's "needs
  you" is a button that brings the next one forward. Each answers the question
  one level further out than the dot: which pane, whether anything at all, and
  how many.
- **The sessions pane.** Every live Claude Code session on the machine down the
  left, what one of them is holding on the right - the narrow-pane shape §5's
  "Narrow panes" already governs, collapsing to one at a time beside another
  pane. It is reached from the line at the foot of the sidebar's tree, which
  says how many sessions are on the machine and how many are not Floti's.

  Three things about it are decisions rather than layout.

  **The list is machine-wide and the detail is Floti's own**, and the pane says
  so with a *heading* rather than a badge. Everything under "Elsewhere on
  this PC" has a different set of knowable facts - no branch, no argv, no
  process tree, no ports, because Floti did not spawn it - and a heading is how a
  list states that once instead of on every row. The degradation needs no
  special case: it is simply what is knowable.

  **Machine data is mono and the sentences are not.** A process name, a pid, a
  port, a path and an argv are all mono at 10.5-11.5px (§2). What a session is
  *called* is a name and is Inter, and the sentences about what Floti could and
  could not see are prose.

  **What a session's agent says it is doing sits beside its name, muted.** A
  title an agent gave its session (`session_title`) is Inter at 11.5px in
  `fg-muted`, after the name on the same line, and it is the part that gives
  way when the row is narrow: the name is what the user calls the session and
  stays whole while it can. A session with no title draws nothing there. The
  detail repeats it as its first fact, and History calls a conversation by it
  when nobody named the conversation by hand.

  **Elsewhere the title is the session's name until a person names it.** A
  session's tab, the pane it fills and its row in the sidebar's tree call it
  by the name given by hand, else its agent's title, else its `-n` name
  (`sessionLabel`), and so do the dialogs and toasts that name it. A child
  keeps the name its parent gave it, because its parent reports on it by that
  name. The tab truncates a title as it truncates any long name, and its hover
  hint carries the session's name and folder. Renaming a tab and leaving the
  field as it opened writes nothing, so the tab keeps following the title;
  clearing the field returns it to the title.

  **A tree that could not be read says "Unknown", never nothing.** This is the
  same rule at another surface - paint nothing rather than a wrong number - and
  here it has an edge the others do not: the wrong answer is not a
  wrong figure but a *reassuring* one. "This session is holding nothing" and
  "Floti failed to look" render identically as an empty list, and only one of
  them means it is safe to start another agent. So the pane carries a separate
  unknown for the tree and for the ports, because the two queries fail
  independently.

  It also **measures itself, not the window** - the pane-header rule below,
  which is about the box a pane occupies rather than about headers. Measured in
  `sessions-pane-dark.png`: docked beside another pane at the window's
  `minWidth` this pane is 171px, where a `sm:` media query is still true, so the
  fact grid painted "Working directory" and "Branch" side by side in 87px each
  and the path came out as `C:\Users…`. The grid, the strip's age stamp and the
  row's chips are all container queries now, and the row's path keeps a floor of
  8rem so the chips wrap to a line of their own rather than starving the fact
  the row is about.
- **The launch warning.** A folder that already has a live session in it says so
  on the launch row, in `warn`, naming the sessions and saying which of them are
  not Floti's.

  It is a **sentence beside the button, not a dialog in front of it**, and that
  is the launch-disclosure rule (below) rather than a softer version of a
  confirmation. Sharing a working tree is sometimes exactly what somebody means
  to do; a confirmation shown every time is one people learn to dismiss without
  reading, where a warning that is simply true on screen cannot be clicked
  through by habit. `warn` and not `danger`, because nothing has gone wrong -
  this is the attention tone doing what it does on the `waiting` dot.
- **Page bars**: a page's own controls sit in one row directly under the tab
  strip, as tall as the strip - scope switcher, what is
  being looked at, counts, the page's controls and a refresh (`PaneHeader`,
  and `PAGE_BAR` for the
  sessions pane). **No mark and no title**: the tab directly
  above already names the page, and a second name a row down is what made the
  header read as a card on top of somebody else's pane. It **measures itself,
  not the window**: any of these may be one of two panes, so a `lg:` media
  query is a question about the wrong box, and asking it is how a page's
  header came to paint its view switcher 100px past its right edge on a 1280px
  screen. Every threshold is a container query on the bar's own content box.

  As it narrows it drops, in this order: the counts (896), the path (672), then
  the page's own controls move to a **second row** rather than going (560),
  and below 384 the scope switcher stretches to take the row. The switcher and
  the refresh survive every step - a page you cannot re-point or re-read has
  nothing left to do. The wrap point is a decision rather than whatever
  happened to fit: the controls take a full line, everything else is hidden
  before it can wrap.

  What is dropped is what something else on screen already says: the scope
  switcher names the scope the path spells out. Nothing that is *only* here is
  ever dropped.
- **Browser pane**: while the page in front loads, a **loading line** runs
  along the address bar's bottom edge: 2px of `accent`, a third of the
  bar's width, crossing it every 1.2s (`animate-load`), drawn over the bar
  so it takes no height and the page never moves. It is indeterminate, because
  Electron says a page is loading and not how far it has got. A 2px line is the
  accent's mark, as the selection bar is, and not a fill: a third of the bar's
  width, shown only while a load runs. With reduced motion it holds still
  across the whole bar. A page's tab in the Browser tab's strip shows a 13px
  spinner while its page loads (a quarter arc turning on a faint ring, in the
  tab's icon colour), then the site's icon, and the globe for a site with none
  or with one that does not decode. The icon is the site's own picture and the one thing in a
  tab Floti does not colour.
- **Empty states** (`EmptyState`): the destination's icon in a 36px well, a
  title saying what is empty in 13px/500, one sentence in `fg-subtle` only when
  it says what to do, and the way on as one button where there is one
  (`action`): the primary button that
  fills the surface, its shortcut after the label in mono ("New session
  Ctrl+N"), or a secondary Try again where it could not look. Each surface's
  wording is the onboarding design's: "No sessions yet", "No history yet",
  "No profiles yet", "No roles yet", "No workspaces yet", "No pages open",
  "No plugins yet". A surface that could not look says Unknown and why in the
  same pattern, never its empty state. In a detail region it centres; at the
  top of a list it sits where the eye already is. A title that says it all has
  no sentence under it: "No sessions yet" stands over **New session** alone. A
  sentence that stays is one the title and the button do not say, such as
  "Select one above to show it here." A filter that matched nothing is not an
  empty state - "No match." on its own line is the whole of it.
- **Terms**: one name for each thing, in every menu, page, dialog, toast,
  tooltip, empty state, aria label and doc.
  - **Role**: a saved set of instructions a session runs as, one file in the
    agents folder. The UI says Role, Roles (the page and its rail entry), No
    role, New role, Role session.
  - **Program**: the agent CLI a session runs: Claude Code, Codex,
    Antigravity. The UI says Program, Default program, a Program picker.
  - **Profile**: saved launch settings (a folder, overlays, a program, a
    model and the rest).
  - **Agent**: only a session that another session started ("Let sessions
    start other agents", "Concurrent agents per session"). Never a role or a
    program. Tool, command, flag, channel, field, folder and identifier names
    (`floti-agents`, `floti agent`, `agents:list`, `backend:`) keep their
    names: they are interfaces, not words a person reads.
- **Stat groups**: a tabular figure in `text-page` over its label in
  `text-meta`, `fg-subtle`. No card.
- **Status bar**: `text-meta` in `fg-muted` straight on the plane, 28px tall,
  with no line over it and none in it: what belongs together stands together,
  16px from the next. On the left, which Floti this is: "Floti 1.2.0", then a
  build that is not an ordinary install (`dev`, `dev · live`, `portable`), both
  in `fg-subtle`, and a newer release (an offer in `accent-text`). The version
  leads because it is what the bar is read for when something is off. Then your
  sessions, each count with its state's mark ("2 working", "1 needs you", "1
  in error", "1 running" with the command glyph for a command child that runs
  and reports nothing, "1 waiting" on work of its own, "2 idle"), or "No sessions running", then each host
  sessions run in. On the right, each plugin's item. What can be pressed is
  only its words, with `fill-faint` under the pointer. The bar names nothing
  that belongs to one agent: which CLI a session runs, and its version, are in
  Settings, and a missing CLI is the banner's to say. The scan time is in
  Settings too: it is a fact about Floti nobody acts on.
- **Section labels**: `text-heading` over a section of a page, `text-label` in
  `fg-muted` over a group in a list or a menu.
- **Launch disclosure**: a control that starts a process gets a sentence
  beside it naming what will run, in 11px `fg-subtle` with the machine parts
  in mono - the program, the working directory, and the argv Floti supplies
  that the user did not type. `ProjectPane`'s "Runs Claude Code in this folder."
  is the short case. It says what runs and where, and nothing that follows
  from it. The sentence is not a tooltip
  and not a confirmation: it is on screen *before* the button is pressed, which
  is also what makes a wrong flag visible rather than invisible.

  The launcher's sentence is the long one, and the one that changes as you move:
  it describes the highlighted row, so arrowing to a conversation turns "Runs"
  into "Resumes", and picking a profile names what it composes and every flag
  it adds.
- **The new-session launcher** (Ctrl+N, or the sidebar's `+`): a palette, not a
  page. It is an `Overlay` with `align="top"`, so the field stays put while
  the list under it grows and shrinks. It is one sheet: the field over one line,
  the list, then the pickers and the sentence under another. The chosen row is
  the chosen fill and nothing else. Five decisions in it:

  - **Six folders, then "keep typing".** A launcher is typed into, and a list
    that never scrolls keeps the field, the folders and the footer in one
    glance. With nothing typed it is ordered by when each folder was last
    worked in, with the one in front first.
  - **A folder's conversations sit under it**, indented to its name, and only
    under the highlighted one. A section of its own at the foot of the list
    could be reached only by arrowing through every other folder, each of which
    would take the section over on the way.
  - **A click highlights; it never starts.** Enter, a double click, or the key
    foot's **Start** does, the sheet's one main button. That is the launch-disclosure rule: the sentence for
    the row has to be on screen before the session runs.
  - **The profile follows the folder until it is chosen**, and the model,
    effort and permission mode follow the profile until each is. A folder
    starts with the profile most about it: among those naming it as their root
    or an overlay, the one composing the fewest folders.
  - **The footer's first picker is Role**, at No role every time it opens.
    Picking one fills the pickers nobody touched with the role's model and
    effort for the program, its permission and its profile, and a `text-meta` line
    under them says whose they are; each stays the person's to change, and
    picking another role changes only the untouched ones. Model and Effort sit
    beside Permissions for every start. A Program picker is drawn only while
    the host has two or more programs, narrowed to the role's. The
    sentence says "as the research-lead role", every flag the role adds,
    that its instructions go in after the project's, and that it can start
    agents where it can; a role that works in a worktree names the
    new worktree, its branch and what it is cut from, and outside a git
    repository the refusal replaces the sentence, in `danger`, and Start is
    off. The key strip's Tab says Role.

  Its foot is the main button at the right, with its key in it, and the other
  keys as buttons that look like hints: the key in mono, the word beside it.
- **A pane's `+`** (after the last tab of every strip): a new tab in that pane,
  the way a browser's new-tab button works. It is a `Menu` first - Session,
  Profile session, Role session, Terminal, Browser tab - and each choice replaces it in the same place
  under the `+` rather than opening beside it, so there is one popup at a time
  and Escape always means "none of this". Whatever it opens lands in the pane
  whose `+` was pressed, focused or not (`placeIn`), and takes its front.

  - **Session** is the launcher as a popover (`NewSessionPopover`): 340px, a `popup`
    hanging from the `+`. It is built for the pointer as Ctrl+N's palette is
    for the keys. Folder and Profile are selects, the folder opening on the one
    the pane is about, or else the one worked in last. Under them are the
    launch sentence and the already-running warning, then **Resume…** (the
    folder's conversations, as a menu) and **Start session**, the main button. After a faded
    rule comes **Recent**: the three folders worked in last, each with the
    profile it would start with. The permission mode is the profile's;
    choosing one is what Ctrl+N is for. **Role** sits between Folder and
    Profile: a picked role's model, effort and permissions are its own here,
    with a line saying Ctrl+N changes them, and the sentence names its tool
    rules without spelling them. Recent's rows start with No role.

    Recent's rows and Resume's are the exception to "a click never starts", and
    they earn it by saying what they run before they run it. A Recent row names
    its folder and its profile, and its hover text is the whole launch sentence.
    A conversation in Resume is reopened in the folder, with the profile, that
    the sentence above it already describes.
  - **Profile session** is the profiles as a menu, pinned first, each with the
    folder it runs in. One click starts it there.
  - **Role session** is the host's roles as a menu headed "Role session in
    <folder>", each with its description on a second line; one no program here
    can run is under a separator, disabled, saying why. Picking one turns it
    into the Session popover with that role picked, in the pane's folder. It
    is disabled, saying why, while the host has no roles.
  - **Browser tab** opens an empty page with the caret in its address bar.
- **A dialog** is one sheet: its icon in `fg-muted` and its title, what it asks,
  and its foot with one main button at the right and a quiet Cancel before it.
  Nothing in it is boxed. A choice whose answers need a sentence, or a list to
  pick one from (a template, a computer, what quitting does), is rows: the
  chosen one has the chosen fill, with no radio and no edge. A question about
  ending or deleting something has the danger button in the main one's place and
  the focus on Cancel. What was refused is said on a tint of `danger` without an
  edge.
- **Templates** (`TemplateManager`) is a sheet of two columns, the list and the
  chosen template, set apart by space. Its sections have headings and no boxes;
  Save is its main button, and everything else in it is quiet.
- **A role's page** (`AgentPage`) has a bar with Form and Source as segments and
  its actions as quiet buttons, and Save at the foot as the main one. The form is
  fields under their labels. A field the host refused has the `danger` line and
  its sentence under it.
- **The restore offer** (after Floti stops without shutting down): a page in a
  tab, not a dialog, opened in front of the focused pane. It is the first thing
  a start after a crash has to say, and somebody may want to look at the rest
  of the window before answering; closing its tab is "not now". One list on
  `surface-raised`, a row per session the crash took - its tab's name, its
  folder and branch in mono, its profile, when it was last spoken to - all
  ticked. A session that cannot come back is still listed, unticked and greyed
  with the reason in place of its folder: one missing from the list would read
  as Floti having forgotten it. The disclosure is one line under the list
  (`claude --resume`, in its own folder and profile, in the tab it had), and the
  primary button counts what it will do.

- **A file tab** (from the Files view or Ctrl+P): read-only, and drawn on the
  pane itself, with no field round it, because it is read beside the
  session changing it, and VS Code is one click away to change it. A single
  click opens a **preview** tab, its name in italic, which the next single
  click replaces in place; a double click (on the row or the tab) keeps it, as
  Ctrl+P does. With a session in front of the focused pane the file opens in
  the **other** pane, opening one if there is only one, so the two sit side by
  side. The tab's name is mono 11.5px. The strip ends with **Open in VS Code**
  as a small quiet button - disabled and saying why where VS Code is not
  installed - then Explorer and copy-path icons, then the pane's own controls.
  The crumb is the path inside the project in mono, the folders giving way
  before the name, and at the right how the file stands against the last
  commit in `fg-muted` beside a 2px `success` bar ("2 lines changed since the
  last commit", short form "2 changed" below 520px of crumb). The lines that
  differ are marked as a diff marks them: `success` at 11% behind the line, a
  2px `success` edge where the gutter meets the code and the number in
  `success`; a removal is a short `danger` tick across the line boundary. A
  26px status line at the foot: caret position, language, line endings, Wrap
  (`filesWrap`, so it holds for the next file), and "Read only". A file that is
  gone, binary or past the size ceiling is a centred notice with VS Code and
  Explorer as the way on, never an empty pane.

  **A note or an HTML artifact opens rendered.** The crumb ends in a small
  segmented switch - **Preview**, **Source**, and for markdown **Edit** - held
  per file. Preview is the note as a page (frontmatter as chips in a row above
  it, only when there is some) or the artifact in its sandboxed frame; Source
  is the plain file view above, git marks and all; Edit is the editor beside a
  live preview, with Save and Revert in the status line - the one place the
  Files view writes, through the snapshotted `content:write`. Entering Edit
  keeps a preview tab. A tab with a draft not on disk shows a dot where its
  close button sits, and the draft outlives the tab going behind another - or
  closing: opening the file again brings it back, marked unsaved. HTML has no
  Edit: an artifact is generated, and its editor is whatever generated it.
- **Ctrl+P** is the launcher's palette shape: field across the top, rows of
  34px - page icon, the file name, its folder in mono `fg-subtle` - with the
  letters that matched in `accent-text` and the rest of the name in `fg-muted`, the files opened lately before
  anything is typed, and a key strip at the foot saying how many files were
  searched and where the list came from. A **Names / Text** switch sits at the
  field's right; **Ctrl+Shift+F** opens it on Text (or, while a terminal
  showing its history has the keyboard, that terminal's find bar), which searches what the
  files say: each file's name once, then its matching lines as 28px rows - the
  line number in mono, the line with the match in `accent-text` at 500. A row
  opens the file on that line, the words selected in source and marked in a
  rendered note. The last answer stays on screen while the next is asked.
- **Artifacts** are the pages agents made, in a tab the rail opens and each in
  a tab of its own. Neither knows what it is drawn in: they are a pane's whole
  content and read only their own width.

  **The grid** is pictures, not rows: what a page looks like is how it is
  found again. A 7:5 tile on `fill-faint`, `rounded-field`, with no edge, then
  the title at 500 with its age at the right, then the agent's mark, its name,
  the session and, where it is not this PC, the computer. One to four columns
  by the pane's width, 20px between them and 28px between rows. Until a
  version has a picture its tile holds words: what it is, its title and its
  line. Over them are the title and count, one search and the order. The host
  has a picture from the first desktop that shows the version; nothing is
  drawn out of sight to make one.

  **One artifact** is its page to the pane's edges, under a bar: who made the
  version and when, then `Version N`, which lists the versions in a 242px
  column at the right, then **Ask for changes**, the main button, and a menu
  with Delete. In a narrow pane, as beside its session, the bar starts with
  the version, a menu, and leaves out who made it. Ask for changes opens a
  field under the button with where it goes at its foot (`To CI cache`,
  `Resumes CI cache`, `Starts a session`); what was typed stays until it is
  sent. Delete asks first. A page brings its own colours: its frame is a
  foreign ground, white under a page that sets none, on the phone too.

  **Share**, before Ask for changes, opens what it is shared by under the
  button, at 424px: **Tailnet** and **Public**, parted by a line, each with its
  address in mono, Open link, Copy link and Stop sharing at the right, or Share
  while it has none. While anybody can open an artifact, `Public` in `warn`
  stands in its bar, in its tab after the title and beside its title in the
  grid. In a narrow pane Share is its icon alone, the bar leaves `Public` to the
  tab and leaves out who made it, and in the narrowest the version is its icon.
- **History** (Ctrl+H) is the same palette shape at 680px, over whatever is on
  screen, taken from a focused terminal as Ctrl+P is. With nothing typed it
  lists the ten sessions worked in last, each a 34px row: the state dot of one
  running now (`StateMark`), its name (the name given by hand, else its agent's title, else
  its first prompt's line in quotes, muted), the agent tag, its children's
  count, and at the right one lower-case word where one is needed, the folder
  in mono and when. Typed into, it is two lists, **Titles and prompts** and
  **Conversations**, each with its own count in the switch at the field's
  right, Tab between them; a conversation is followed by its matching lines as
  28px rows. A lead's children unfold under it with the Sessions tree's
  hairline guide. Under the list, below a line, a preview gives the facts in mono
  and the sentence saying what Enter runs, so a click only highlights. A count
  that could not be read says Unknown, never 0. A conversation opens read-only
  in a tab of its own: turns run across the column, the user's on the
  faint fill, tool calls folded to one mono line. The match it stands at is on
  the chosen fill.

## 5b. Shell chrome

- **The frame**, left to right: the **rail**, the **sidebar** (256px), then the
  **panes**, all on one plane with one line in `border` between the sidebar and
  the panes and between one pane and the next. The title strip is above it all
  and the status bar below. With space between panes set, the sidebar and each
  pane have an edge of their own and the canvas shows between them.
- **Title bar**: Floti draws its own 36px strip - the accent mark alone, at
  24px, and the drag region. Nothing else lives in it: the theme
  toggle went to Appearance, and Settings to the rail. Each OS puts its window
  controls into it its own way (`main/chrome.ts`):
  - **Windows**: the native bar is hidden and the Window Controls Overlay
    paints the min/max/close buttons at the right in the theme's `bg` and
    `fg-muted`, retinted on every theme change. The strip keeps 144px clear
    at its right for them, and the mark sits centred over the rail so the two
    read as one column.
  - **macOS**: the native bar is hidden (`hiddenInset`) and the traffic
    lights sit at the left, centred in the strip (14px in, 10px down). The
    strip's first 80px are theirs - nothing interactive, no mark, no page -
    and the mark sits in its 48px column right after them. No right reserve.
  - **Linux**: the native frame stays, and the strip sits under it as on
    Windows.
- **The mark** (`FlotiMarkIcon`): the longship in one colour, filled with
  the text token of where it sits - `accent` in the title bar (24px; at 20 the sail, dragon and waves crowd), `fg-muted` in
  the New workspace and profile dialogs' headers (16px), `fg-subtle` at 35%
  opacity as the welcome pane's 192px watermark. Never under 16px: below it
  the shields and waves close up. A filled mark in accent is a glyph, not a
  flood: at 24px it lays about 210px² of ink, under the 256 a checked 16px
  checkbox fills solid, so it sits on the near side of §1's line as the
  `busy` dot does.
- **The app icon** is the ship's dragon alone, white with its ember eye on
  `#12131f`, its neck running off the bottom edge: on a circle on Windows,
  Linux and Android, and on a square its system rounds on macOS and iPhone
  (`icon-dragon-circle.svg` and `icon-dragon.svg` in `assets/brand/`). At 16
  and 24px it is closer on the head. It is the same for every theme because
  the taskbar is not Floti's to theme. `pnpm icon` cuts it from the colour
  mark and renders every size, the phone's splash included; nothing is drawn
  for it. The ship stays the mark inside the app and in the lockup. The
  artwork's colours are not tokens: no component draws in them. The lockup (the mark and the word) heads the README and is not
  used in the app's chrome.
- **The rail**: 48px of 36px icon buttons, `rounded-field`, each
  a 20px glyph (`RAIL_ICON`) drawn with a stroke thinned to keep the 1.6px line
  of the rest of the chrome - bigger, not bolder. Ordered by how often each is
  reached for rather than by feature - Sessions,
  Profiles, a space, then Files, Artifacts and the browser, and
  Settings pinned to the foot. The order is a fact
  about how Floti is used, so it is fixed rather than learned: a rail that
  reordered itself would move under muscle memory.

  **A right-click lists every destination with a tick** (a `Menu`), as VS
  Code's activity bar does; unticking one takes it off the rail
  (`railHidden`), and a group left empty takes its space with it. Settings
  is listed ticked and disabled: it is where the rest come back from, and the
  setting's validator refuses it outright. Hiding is not disabling - Ctrl+P,
  Ctrl+N and every other way in still work.

  An item is one of two kinds and says "here" differently. A **view** swaps
  what the sidebar shows - Sessions, Profiles, Files, Settings - and is current
  with the chosen fill; pressed again, it puts the sidebar away. A **page** opens
  a tab in the focused pane and is current, with `fill-faint`, while that tab
  is in front.

  **The rail starts a piece of work; a tab carries it on.** Clicking a tab
  while the sidebar is open switches it to the view the tab belongs to,
  pointed at the tab's own row: a session's or a project page's tab brings
  Sessions with its row unfolded and scrolled to, a file's tab brings Files on
  its project with every folder down to it open, and Settings' tab brings its
  sections. A tab with no list of its own (a conversation from History, an
  artifact, the Browser) leaves the sidebar alone. A put-away sidebar stays put away: only
  a rail icon, the sidebar's own controls or a request for one of its views
  (a link to Files or Settings, a session's `floti desktop open`) opens it,
  and only the user closes it. Only a click on a tab switches the view: focus moving between two panes does not, or a session beside a file
  would flip the sidebar on every click across. A maximized pane keeps the
  window, and the view still switches for when it is given back.

  **Settings is a view with a page.** The sidebar lists its sections as
  sidebar rows in two groups, each under its label, and the pane shows the
  one picked: its title in `text-page`, then its groups, each with a
  `text-heading` and set apart by an `.island-rule`. A setting is a row with its
  label and hint at the left and its control at the right, with no box and no
  line between rows. One that is on or off is a `Switch`; a list of things to
  tick keeps its checkboxes. **Floti desktop** is this
  computer's window and what it keeps: General, Appearance, Terminal,
  Sessions, Browser, Files, Hosts, Devices. **Floti host** is what each host
  keeps and enforces for every session on it, whichever window started it:
  Programs, Tools, Agents (the limits on sessions that start sessions), Workspace, Plugins, Secrets, Archive, Updates. While more than one host is connected the Floti host
  label carries the host switch, which picks for every section in the group;
  with one, the host's name sits beside the label in mono. Desktop
  sections never follow the pick. A host section names its host on the line
  under its title ("On `buildbox`.", the name in mono), and changes save on that host as they are made.
  A picked host that cannot be reached shows its values as Unknown (mono,
  `fg-subtle`, the rows at 60% and in their places) under one notice on
  `fill-faint` with a `danger` warning glyph,
  saying that it cannot be reached, with a link to Settings › Hosts - never
  defaults. A section that is one group is that
  group: the title is the page's and its hint is the line under it, with no
  heading of its own. Opening Settings from anywhere opens both.

  **The host switch** (`HostSwitch`) is the one control every surface that
  shows one host at a time uses: History, Files, Roles and Settings' Floti
  host group. It is a segmented control while it has at most three hosts and
  they fit where it stands - measured, not counted, so one window changes form
  as its sidebar narrows. Otherwise it is a button on `fill-faint` naming
  the shown host (mono for a host on another computer, cut with an ellipsis),
  with its state's ring (`success` while connected, `danger` while
  out of reach) and a caret, which opens a `Menu` of every host the window is
  connected to or trying to reach, in Settings › Hosts' order with This PC
  first: each with its ring and its state on the right (`danger` for out of
  reach), the shown one ticked. A host out of reach can be picked; its surface
  says why it cannot be read.
  The rail sits outside the sidebar's `aside` on purpose: it is a column of
  titled buttons, and inside the `aside` every "first project row" selector
  would land on it.
- **Start-up** (`StartupSteps`): from the window's first frame until its
  layout arrives, the panes' place holds one island, as the welcome page is,
  saying what Floti is doing: the label "Starting Floti" over the steps of
  main's connect to this PC's host (`hostLink:step`). Installing the host and
  connecting are always listed; starting it, or updating it to `<version>`,
  once it is the step. A step done takes a `success` check, the
  one under way the page tab's spinner (still under reduced motion) and `fg`
  text, a step to come a faint ring in `fg-subtle`. A step that has run 4 s
  says what it waits on and the seconds so far in mono ("Waiting for this
  PC’s host to start · 6 s"), so a slow start reads as slow, not hung. `ready`
  keeps the view up until the layout is there, so the window goes from the
  steps to its panes with no empty pane between. A host that refused this
  Floti or cannot be reached is the host notice's to say; the steps step
  aside for it, through main's retries too. Where there are then no panes to
  draw, the island says only "Waiting for this PC’s host…"
  (`StartupWaiting`), never the
  welcome page, which would offer folders the host cannot read. This PC's
  group in the tree says connecting meanwhile, with "Installing the host…" or
  "Starting the host…" under it, and waiting while the host cannot be used.
- **Panes**: the window split any way, as VS Code splits its
  editors - side by side, one above the other, and either inside the other -
  each a tab strip, a crumb row for a session's or a file's tab, and its body.
  Any tab may sit in any pane - a session beside a session, a session beside
  the project page it came from, a conversation read back under both - which is what a pane is
  for. There is no count of them; a pane is not split below 200 by 140px, and
  that is what stops it. A pane is named by its place in reading order, left to
  right and top to bottom: "First pane", "Second pane". A new tab opens in the **focused**
  pane, the one last pressed anywhere inside (taken in capture, so a terminal,
  a list or the strip all count). A session tab can hold several terminals.
  Its terminal fills the body edge to edge on its own ground, or, for a parent
  whose pane has room, takes 55% of it beside its children's cards, each on the
  same ground under a themed header (below, "A session's tab holds its
  children"). A page is drawn on the pane's own surface (§3, "A page draws no
  box").

  A strip with more tabs than fit scrolls sideways under the wheel, and its
  only sign of that is a 4px thumb along its foot with no arrow buttons -
  Windows' `thin` scrollbar took 10px of a 36px strip and painted arrows into
  the first and last tab.

  **A tab is split off by dragging it onto a pane.** Over a pane, below its
  strip, the pane is read in VS Code's thirds: within a third of a side is that
  side, the nearest at a corner, and the middle is the rest. A side opens a new
  pane there taking half of this one; the middle moves the tab in, as dropping
  it on the strip does. The **preview** is the part of the pane the tab would
  take - drawn over the whole pane, strip included, the chosen fill inside a 1px
  accent edge at `rounded-field`, sliding between zones in 100ms - and it
  is drawn only where the drop would do something: not the middle of the
  tab's own pane, not a side of a pane whose only tab it is, and not a side of
  a pane too small to halve, where the pointer means the middle instead. A
  browser page is a native view over all of this, so it is off the screen for
  the length of the drag, with a still of itself in its place.

  Every divider is the line between two panes, 1px of its own that nothing
  painted over a pane covers, with a 9px target; it goes accent under the
  pointer. Where the panes stand apart it is the gutter, with a 3px
  `border-strong` grip. Dragging one moves only the two panes either side of
  it, neither below its minimum; double-clicking shares its split evenly. The
  shares are part of the saved layout, written once when the drag ends.
  A **`+`** follows the last tab (§5, "A pane's `+`"). The tabs scroll in a box
  that grows to fit them and no wider, and the `+` sits after that box rather
  than inside it, so it stays in view when the strip scrolls.
  Each strip ends in the pane's own controls: **split** (send the front tab to
  a pane of its own on the right, or to the pane beside this one; Ctrl+\\),
  **maximize** (this pane takes the window, sidebar and all; again to give it
  back; a tab dropped at its side gives the window back too, so the new pane
  can be seen), and, while there is more than one pane, **close**, which hands
  its tabs to the pane that takes its room rather than closing them - a layout
  button that ended sessions would be a destructive control in disguise.

  **A session's tab holds its children** (Settings > Sessions, "Show agents in
  the tab of the session that started them", on by default and kept per device). When the pane has
  room - the parent keeps 80 columns at its fixed 55%, and a child 60 columns
  by 8 rows, at the terminal's font, measured as the terminal measures, inside
  the gutters and hairlines the terminals sit in - the
  parent's terminal takes 55% of the pane's long side and its children stand on
  the other 45% on the `surface` ground, in a column on the right of a pane at
  least as wide as it is tall and in a row below the parent in a taller one,
  one line in `border` between the two and between the cards. A pane
  without room shows the parent alone, filling the tab. The parent's terminal
  is never rebuilt by any of it, and it keeps 55% while any child is in the
  family, so it does not reflow as cards shrink and swap.

  **A command has no card until it is opened.** A command a session runs
  (`floti agent run`) is its chip in the crumb and its row in the tree from the
  start, takes no room, and never resizes the parent; a parent with only
  commands is drawn alone, filling the tab. Its peek's **Open** gives it a card,
  and **Close** on that card puts it back to its chip. "Show commands beside
  their session", under the setting above, off by default and disabled while
  that one is off, gives commands cards as agents have.

  **A card is the child's terminal under a one-line header.** The terminal is
  on its own fixed ground (`terminal`, §6), padded 8px by 10px, and it is made
  without the keyboard: the parent keeps the caret, and the card's cursor is
  the outline of a terminal without it until its terminal is pressed. The
  header is 26px on `surface` with a line below it, in `text-secondary`: the
  state's mark, the name in weight 500, its agent as a quiet tag, the state and
  for how long at the right in `text-meta` `fg-muted` ("Working · 4m"), then
  **Open as tab**, **Stop** and **Close** as quiet buttons, Stop in `danger`.
  Close puts the child away and stops nothing:
  it keeps running, leaves the family view, its card going to the next child
  that wants one, and is shown by its chip in the crumb and its row in the
  tree until its peek's **Open** puts it back in its place. A command child (`floti agent run`) has `CommandChildIcon`, 12px, where the mark
  would be, in `success` while it runs, `fg-subtle` once it exited 0 and `danger`
  for any other code (`commandTone`), on a card, a shrunk
  header and an ended header alike; its tag reads "command" where an agent's
  names its agent, its
  running header counts its seconds ("Running · 5s", then "Running · 1m" from
  a minute on), and its ended header reads "exited 0 · 14:52" ("exited <code> · <time>") with
  **Close**; a command the host ended (Stop, its parent, the host) reads
  "Stopped · 14:52" ("Stopped by you" after this window's Stop) in `fg-subtle`,
  because the number a system gives a process it killed is not an exit code. An exit code
  is the number the OS reports wrapped to a signed 32-bit value (a crash such
  as 0xC0000005 reads "exited -1073741819"), everywhere the window says it. The
  command's own tab says the same in its ended bar: "Stopped" for one the host
  ended, in the bar's ended tone (`fg-muted`, the ended mark) and never `danger`, and "Session exited with
  code <code>" in `danger` for one that exited on its own with any code but 0.
  Pressing the words shrinks the card; Stop asks first, in the
  window's one question for ending a running session ("*name* is still running
  on *host*. Ending it stops the Claude Code session in *folder*.", End session / Cancel, Cancel focused; the
  folder is set in mono in `fg`). The children that do not fit at 8 rows are **one-line
  headers** at the end of the column, or under the row: the same 26px with a line
  above, only the mark, name and state, and pressing one shows that
  child and shrinks the last card in its place. Stop turns the card into the
  header of a child that ended, reading "Stopped by you" and the time. A child
  that ended is a header saying how and when ("Stopped by you · 14:52" when
  the user stopped it from this window, "Stopped · 14:52" when its parent or
  another client did, "Done · 14:52" when it exited by itself) with **Close**, its mark the ended one; the words open its last
  screen under the same header, input off and no Open as tab or Stop, and Close
  takes it out of the family view and leaves its row in the tree. A family with
  no card says "Select one above to show it here." in `fg-subtle`,
  11.5px.

  **A child's report is a note under its card's header**, from the child's
  `agents_report` until its next turn starts: "Reported done", "Reported
  stuck" or "Note" in weight 500 and the start of the report on one line, in
  `text-secondary` on `fill-faint` (`fill` under the pointer), laid over
  `surface` because the terminal's ground behind it is dark in every theme,
  with a line below, at least 30px high. It is one button. Pressing it
  shows all of the report wrapped as one paragraph, with no height limit, and
  pressing it again folds it back to the line; the card's terminal gives up the
  room. A running agent child's card has one while it reports, and so does a
  child that is open as its own tab, above its terminal; a command child's, a
  header and an ended child's last screen never do. Keyboard focus on the note
  takes the page's ring, 2px accent at 2px outside the note, drawn whole over
  the header and the terminal beside it and not inset like the card header's.
  The note is as wide as the pane, so a pane clips with `overflow-clip` and
  `overflow-clip-margin: 4px` (`FOCUS_RING_ROOM`) and the ring is whole at the
  island's edge, over its border and the gutter.

  **A child that needs a person is in warn wherever it is drawn.** Its row in
  the Sessions tree has the waiting mark and says "needs you" in `warn`; its
  parent's row counts such children in `warn` after its name, kept while
  the family is folded away; a shrunk header has the waiting mark and a chip has its name in `warn`. A card takes a
  1px `warn` edge at 55% all round, drawn over its header and terminal
  (`pointer-events: none`, so it takes no press), and that edge is all a shown
  child gets: no toast.

  **Closing a parent's tab asks in the window's one question for ending a
  session**, and lists the children that end with it: a 26px row each on
  `surface-raised`, `rounded-raised`, 12.5px `fg`, with the child's dot or
  terminal glyph, its name, and at the end in 11px mono `fg-subtle` its agent
  and branch ("reviewer · main"; "command · pnpm test" for a command, with the
  command line cut by an ellipsis where it is longer than the room and the
  whole line in the row's title). The sentence above the list reads
  "Ending it stops the Claude Code session in <folder>. It also ends the 3
  sessions it started:". A child started to outlive its parent is not
  listed: one 12px `fg-muted` sentence under the list says it keeps running.
  The button counts
  what ends, parent included ("End 4 sessions", "End session" when nothing
  else ends), and Cancel has the focus. A host's own question, asked of this
  window for a tab another client closed, is drawn the same and names the host
  as the window's questions do ("this PC’s host" for the local one); the frame's
  "on This PC" is this document's wording of that name, not a second one.

  **A parent shown alone has its children in its crumb.** A pane that fails
  the room rule, or a device with the setting off, draws the parent's terminal
  alone, and the crumb holds each child, running or ended, as a chip at the end of the
  row, before the status; a running child out of the family view, closed or a
  command never opened, has its chip there whether the view is drawn or not, and
  so has a command that failed, its glyph in `danger`, until its peek has been
  opened and closed, the parent runs a later command, or the parent ends. A chip
  is the child's state mark or,
  for a command, its terminal glyph, and its name in `text-meta` `fg-muted`,
  with nothing round them. A command whose program reports has the state's word
  after its name. Under the pointer it has `fill-faint` and `fg`, and
  `fill` while its peek is open; a child that
  needs a person has its name in `warn`. A chip opens that child's peek under
  itself (`aria-haspopup="dialog"`), so the children are on screen with the
  sidebar closed.

  **The peek is a popover for a child with nowhere on screen here**, opened
  from its row in the Sessions tree (beside the row) or from a chip (under it),
  470px wide, drawn as every `popup` is. Beside a row it sits level with the row's top; under a chip its
  left edge is 8px left of the chip's (and 8px inside the window), 6px below it. It is an overlay (`overlayMounted`), so a browser view stands
  down for it; Escape, the close button and a press outside close it, and
  focus goes back to the row or chip. Top to bottom: the child's mark, name and
  its state in words in the state's tone, with the close button at the end; the facts as
  mono `fg-muted` 11px rows (an agent's Agent, Folder, Branch and Mode; a
  command's Command in `fg`, Folder, Branch and Runs in, "your shell, pwsh",
  with no Mode and no report; its glyph and word tone what its program reports,
  or success while it runs, `fg-subtle` and neutral once it exited 0, `danger` for any other code); its screen, live and
  read-only through the host's watch-only attach, on the terminal's ground in a
  box that spans the peek's width: the child's whole grid at its own cols and
  rows (the host says them with `session:size`; 120 by 32 when it cannot), in
  mono at the terminal's own line height and at the largest size up to 11px at
  which every column fits the box's width and every row down to the last with
  anything on it fits the box's cap, so nothing is cut off, drawn smaller and
  never stretched so the text stays sharp, in a box as high as those rows up to
  its cap (the larger of 150px and what fits in the window under the peek's
  other parts, at most 360px; 150px while there is no screen yet), with no
  cursor. A command peeked while it runs has the box at that cap from the
  start, and keeps it when it ends, so Stop and Open never move as it prints. Then its last report on `fill-faint` at
  `rounded-field`, under a "Last report · done" label in `text-label`; and the foot: "Open it as a tab to type." in
  `fg-subtle`, Stop in `danger` (it closes the peek and asks, as stopping any session does), and Open as tab as the main button. A running child out of its parent's family view, closed or a command never opened, also has **Open** after Open as tab, which is the main button while Open as tab is an ordinary one: it closes the peek and puts the child in its card, and the foot reads "Open it to type." Open never gives a child a tab; only Open as tab does, and there is no Open where the tab draws no family view. A
  child that has ended gets a peek too: its word says how it ended ("stopped", "ended", or "exited 0" for a command), its screen is
  the last one this window received, with "Session ended. No output to show." in its place when it ended before any reached this window, and there is no Stop. A command in that case shows its last lines instead (its host keeps 40): plain mono text at 11px in `terminal-fg`, wrapped to the box and scrolled to the end, over "Session ended."; one that left none, or whose host is too old to give them, says there is no output. The Permissions row says the mode in lower case ("ask first").

  **A child that needs a person has a toast, and a window that connects to a
  host has While you were away, which lists the standing notices this device
  has not shown before.** A notice this device was given once, before a
  dropped connection or a restart, is not listed again; it stays in the
  notices until it is dismissed or its cause goes. Both are drawn as every
  `popup` is, the toast 330px wide and the list 372px (each no wider than the room left of the panes, less the 8px inset and the 4px gutter, so a narrow sidebar
  makes them narrower and not cut off), drawn in one stack at the window's left edge, 8px in and
  just above the status bar, over the rail and the sidebar. That is where no
  browser view reaches, so they are not overlays and do not stand the page down;
  with the sidebar hidden the stack is over the panes and does stand it down.
  The stack is not drawn while a peek or a question is up, and comes back when
  it closes.
  The toast has the waiting mark, "worker-2 needs you" in `text-strong`, a
  close button at the end, a `fg-muted` 12px sentence (what it waits on and
  who started it), and Show (a child in a shrunk header) or Preview (a child with
  nowhere on screen) beside Open as tab, its main button. A child shown as
  a card gets no toast: its warn edge says it. While you were away on the
  host's name has its close button in the header and a row for
  each notice: the waiting mark (the error's cross for an error), what it is about in `fg` (for an error, what happened: "worker-2 ended in error", "worker-2
  couldn’t start" or "worker-2 reported an error"), the sentence in `fg-muted`, and Preview and Open as tab for a child that
  needs you or Dismiss for a refused start or an error. Its close button closes
  it in this window only. The frames draw the stack at the right edge; here it is
  at the left so that it cannot sit under a browser view. Each away row reads
  "Waiting on a permission prompt since 03:12. Started by api-refactor."

  **A refused start leaves a one-line notice under the parent's children in the
  Sessions tree.** It sits at the children's indent on `fill-faint` at
  `rounded-field`, in `fg-muted` with "Limit reached."
  in `fg`, then one short sentence naming the parent that asked, the time
  and the limit that held ("api-refactor asked for a fifth agent at 14:41. A
  session can run 4 at once."), the host's own longer sentence on hover, and
  below it the buttons: Allow 16 more (the starts limit only, the main
  button, for that parent alone), Settings › Agents and a quiet Dismiss.
  Pressing Allow removes the notice and lets the parent start again.
- **Agent worktrees**: a project page for a folder on this PC lists the
  checkouts Floti made for its agents in a section of its own, under the
  sections above it and shown only when the repository has any. One row each:
  the worktree's name and branch in mono, the session that worked there with its
  state (running or ended), a warn-toned "Uncommitted changes" where there are
  some, and a quiet secondary **Remove**. Remove asks nothing first: a clean
  worktree's removal loses nothing and its branch stays, and a removal the host
  refuses (uncommitted changes, a running session) shows its sentence in the
  danger tone under that row, which stays. It is read when the page opens, after
  a removal and when a session in the project starts or ends.
- **Project shell**: a project page carries a plain shell (PowerShell, cwd at
  the project) as a terminal below it. It is furniture, not a session:
  no row, no history, no notification. Each page owns its shell and its
  handle, so two projects' pages in two panes are two shells.

  **A third of the page is where its height starts, not what it is.** The
  proportion is the default and the argument for it is a row count: about a
  third gives a tall display the 15 rows PSReadLine needs before it will draw
  its ListView, while a small window keeps most of its height for the project
  pane. What that never justified was being the only value, so the line
  between the two is a **drag handle** - the split view's divider turned: one
  `border` line, or a 3px grip in the gutter where the panes stand apart, accent
  under the pointer, with an 8px target. Dragging moves the shell's top edge,
  double-clicking returns it to the default.

  It is bounded at both ends and the two bounds are different in kind. The
  ceiling is **half the column**, so the project pane is never the smaller part
  of the page it names. The floor is **180px**, a pixel figure rather than a
  percentage because "still enough rows to be a terminal" is not something a
  percentage can say - the same 12% is a working shell on one monitor and four
  lines on another. Where a window is short enough that the two disagree, the
  floor wins. There is no pixel *ceiling*: a fixed one is what made a tall
  monitor useless, the extra height going to a project pane with nothing more
  to say.

  The height is **one setting for every project** (`projectShellHeightPct`),
  because the question it answers - how much terminal do I want - is about the
  person and their monitor, not the repository. Per-project heights would also
  mean the page's proportions moved as you moved between projects.
- **Every drag surface, and what a move must carry.** A gesture that tracks the
  pointer over time is only a drag while a button is held, and a handler that
  does not check `buttons` will follow a pointer that is merely passing over it.
  That is not hypothetical: the session divider did exactly that, and because it
  did, no drag in Floti had ever been exercised by a check - the drivers were
  sending `sendInputEvent` moves with no `leftbuttondown`, Chromium was
  delivering them as `buttons: 0`, and the divider was answering them. The
  arrangement looked correct from both ends for as long as it existed. The
  complete list:

  | surface | how it tracks | requires the button |
  |---|---|---|
  | pane dividers | `mousemove` on `window` | yes - `buttons === 0` ends the drag, and writes where it ended |
  | project shell handle | `setPointerCapture` | yes - capture, and `hasPointerCapture` gates each move |
  | tab reorder, and a tab onto another pane or a pane's side | HTML5 `dragstart`/`drop` | n/a - the platform owns the gesture; the drag ends at the window's `drop`, because the tab's own `dragend` is lost when its strip goes with it |
  | profile list reorder | HTML5 `dragstart`/`drop` | n/a |
  | terminal text selection | xterm's own handlers | n/a - not Floti's code |

  The pointer-capture form is the better one and the divider is the older one;
  capture also fixes the case a `buttons` check only mitigates, which is a
  release *outside the window* that delivers no `mouseup` at all. A new handle
  takes capture. The HTML5 rows are a different event family that
  `sendInputEvent` cannot produce at all, which is worth knowing before writing
  a check for one.

  A driver drives these with **`drag()`** (`main/bridge.ts`), which holds the
  button, and counts what was delivered with `tracePointer` - so "the app
  ignored it" and "it never arrived" stop being the same red line. `SESS-15`
  and `S-21` both assert `buttons: 1` for exactly that reason.
- **Narrow panes**: the sessions pane is a bounded list beside a detail, and
  that needs roughly 700px
  before both are readable. In one of two panes none of them get it, so each
  collapses to **one at a time**: the list until something is
  picked, then the detail alone with a `‹ Back` row above it (`PaneBack`).
  Clearing the selection is what puts the list back, so the back row and the
  pane's own empty state stay the same thing. At full width both show and
  nothing swaps - a click saved is not worth a layout that moves. The strip
  above them degrades on its own schedule and by its own measurements - see
  **Page bars** - because the divider is bounded at 20% of the row, which is
  a pane of about 195px on a 1280px screen and 119px on the narrowest window
  the app will open.
- **Sidebar**: 256px, showing the view the rail chose. A header as tall as
  a pane's (`h-strip`) names it in `text-heading` and carries its few actions as 28px icon
  buttons; the view fills the rest. Three views so far:

  **Sessions** is the tree, and the window is sessions first because the day
  is. A filter field ("Filter projects and sessions") over **Pinned**, then the
  workspace groups, then **Elsewhere**. Every project is one line; a project with
  sessions in it opens out to show them beneath it, and folds to one line with
  the most pressing session's dot beside its name. A filter matches a project
  by its name, its path or the name of anything running in it, and opens every
  group it matched. The header's actions are rescan, new workspace and add a
  folder; the foot of the island is one line naming how many sessions are on
  this machine and how many are not Floti's, which opens the sessions pane.

  **Files** is one project's tree. The header carries the project beside its
  title - a 22px outlined pill naming it, over the platform's own list - and
  Explorer and VS Code for the whole project as its actions. The project
  follows the pane in front (a session's folder, a file's project) until the
  pill picks another. Under the header, a **Go to file** field that is a
  button: it opens Ctrl+P. Rows are 24px - caret for a folder, the page icon
  for a file, the name - and git's short letter at the right in mono 10.5px
  (`M` in `warn`, `U` and `A` in `success`, `D` and `!` in `danger`, `R` in
  `accent-text`); a folder holding a change wears a 5px `warn` dot there
  instead. Under the pointer or the keyboard, the letter's slot shows the row's
  hand-offs - VS Code, Explorer, copy the path - as 20px icon buttons. The file
  in front of the focused pane wears the selected-row recipe. Ignored folders
  are listed greyed and never opened; `.git` is not listed. A project git could
  not be asked about says so on the island's foot in `warn`, and one outside any
  repository says it has no changes to mark - neither is drawn as clean.

  **Profiles** is the profile list, with Import and New in the header. It is
  only mounted while it is the view. A profile is a row of two lines, its name
  and what it adds, with its workspace at the right in `fg-subtle`; under the
  pointer its actions take that place. **Roles** is the same rows, with what
  could not be loaded and what ships with Floti under labels of their own.

  A workspace group's header is a caret, the name in `text-label` `fg-muted`, the
  project count, the template it was built from in mono where the manifest names
  one, and a running-session count at the right, the counts in `fg-subtle`.
  Groups are separated by 12px of space, never a line.

  **Pinned** sits above the first group and holds the projects somebody lifted
  out of their workspaces. It folds away like a group - the same caret in the
  same column, its projects indented as a group's are - and its label is a
  group's with a pin before it.
  **Only projects are pinnable** - a pinned workspace would be very nearly the
  collapse state the group already has. Pins are flat and cross-workspace, so a
  pinned project appears **once**, in the section and never also in its group,
  and the section sorts by name, since path order is workspace order and that is
  the arrangement being escaped.

  **Elsewhere** holds Floti's sessions whose folder is no project the scan
  found, so every session Floti hosts has a row somewhere.

  **Hosts on other computers** each get a group under their own header after
  this PC's, and the list ends with an Add a host line. A host's header is a
  9px ring, the host's name (a remote host's in mono, as machine data),
  and one 11px word at the right saying where the window stands with it. Under
  the header, while the host is not live, one plain line says the same thing,
  all of it in 12px `fg-subtle`, centred, the way "Scanning…" is (the line its
  link last wrote in mono 10.5px): it is a moment of waiting, not an empty
  state. The group says one of six phases:

  | phase | dot | word | line at the top of the group | rows |
  |---|---|---|---|---|
  | connecting: nothing heard yet, or retrying before it was ever live | `fg-subtle` ring | "connecting", `fg-subtle` | "Connecting to build-box…", and why it waits where there is more to say | dimmed |
  | loading: connected, its sessions not listed yet | `success` ring | "loading", `fg-subtle` | "Loading sessions…" | as read |
  | unknown: connected, and listing its sessions failed | `success` ring | "unknown", `warn` | the empty-state pattern's Unknown: "Floti could not list the sessions on build-box." and why, with Try again, which lists them again | as read |
  | live | `success` ring | none | none | as read |
  | reconnecting: the connection dropped after it was live, and Floti is trying again | `warn` ring | "reconnecting", `warn` | "Reconnecting to build-box…"; once a retry has failed, the reason as every surface words it (`classifyHostFailure`), the line its link last wrote, and Try again, which reconnects now | the last ones, dimmed |
  | unreachable: never live in this run and its link fails, or stopped by what only the user can fix (its key changed, its floti refused this one) | `danger` ring | "unreachable", `danger` | the reason; where its link failed or its host is not installed, the line its link last wrote and Try again; where only the user can fix it, the reason alone, and Settings > Hosts says what to do | the last ones, dimmed |

  A host that was live never turns unreachable because its retries fail: a
  laptop that wakes before its network is up says reconnecting, and why, for
  as long as Floti is still trying. Try again is offered only where it can
  help. Dimmed is the rows at 50% opacity; the line sits above them and is
  never dimmed, because it is what the host says now. A floti that is not this
  one's (too old, newer or older) says so in the word's place, as it does on
  the Sessions page.

  **A host says it has nothing only once it has listed its sessions.** The
  empty state ("No workspaces on build-box yet") and this PC's "No sessions
  yet" draw only in the live phase; before it, the group's line is
  all there is. It is the "Unknown, never nothing" rule again: a host still
  connecting and a host with nothing on it would otherwise look the same, and
  only one of them means its sessions are not coming. A listing that fails
  says Unknown rather than loading for ever. This PC's group says "connecting"
  until its own host answers (with why it waits while floti is prepared or its
  host started), then "loading" and "Loading sessions…", or Unknown, the same
  way until that host has listed its sessions.

  **Files and the rest are destinations on the rail, not rows here.** Each
  of those views owns its own picker, so its way in carries none. They were
  per-workspace links once, which made a pane reachable only through a workspace
  that happened to be expanded; a destination a collapsed group can hide is a
  destination that can be lost. A **project page may still link to Files,
  scoped to itself**: what a link from a project adds is the scope, and it is
  a **secondary button** at the far end of the page's action row carrying the
  rail's icon for its destination, so the two read as one object.
- **Project rows in the tree**: one line - caret (only where there are sessions
  to show), kind icon, name, and the branch in mono `fg-subtle` at the right,
  where it gives way first. Under the pointer the branch's slot shows a terminal button
  (start a session here, no page in between) and the star, by the rules in §5.
  The row's own click opens the project's page. The icon stays because workspace
  / repo / plain folder is the one thing a name and a branch cannot say; the
  rest of what git knows is on the page.

  A pinned row whose folder is no longer there keeps its place and says so, in
  History's own words - **`folder gone`**, in `text-meta`. It is **not a button**: a pin is a deliberate act and an
  unplugged drive is not a decision to un-pin, but a row that offered a launch
  which would fail is worse than a row that says why it cannot. Its star is the
  one thing left to do to it, so that one is shown outright.
- **Session rows in the tree**: one line each, `h-line` high, indented under
  their project to start beneath its name - the state's mark, the program's, the
  session's name in `text-body`, and one short word at the right in
  `text-meta`: "needs you" in `warn`, how long it has been working ("4m"),
  how long it has waited on work of its own ("waiting 10m", and "waiting" under a
  minute), "idle", "ended". Where "waiting 10m" would cut the name the time goes,
  and the word always stays; the row's label for a screen reader keeps the time. The name is in `text-soft`, and in `fg` on hover, for the session in
  front of the focused pane and for one that needs you; the word is in
  `fg-subtle` unless it is "needs you" or a failure in `danger`. The session in
  front of the focused pane has the chosen fill, the ones in front of the other
  panes `fill-faint` - the same split the panes' tab strips make - so the tree
  and the panes agree about what you are looking at. Pressing one brings its tab
  forward wherever it is.

  A session somebody started outside Floti is listed under its folder too, its
  mark dimmed and its word "outside Floti", because it holds a working tree
  exactly as hard as one of Floti's does - the reason the listing is
  machine-wide. It has no tab, so it opens the sessions pane on itself.

  **A session another session started sits under that one**, one step in
  (16px), whatever
  folder it runs in, so a family is read in one place and not looked for across
  the folders it works in. The step is the whole of it: no line joins the rows. A
  child's row is an ordinary session row, except that a command a session ran as
  a child has only a 12px terminal glyph, where the program's mark would be so
  that its name lines up with the others', in the tone of what its program reports or `success` while it runs, `fg-subtle` once it has ended and `danger` if it failed. The glyph is
  `CommandChildIcon`, its own drawing on a 12-unit grid shown at 12px (a screen
  of 10 x 8.5 units, a 1.25 stroke, a prompt chevron and an underscore), not
  `TerminalIcon` scaled down.

  **A parent folds its children the way a project folds its sessions.** The
  caret stands in the column before the mark, which it does not move. A parent
  counts the children that need you after its name, their mark and the
  number in `warn`, and says nothing when none is. A fold is absent-means-open,
  and while the children are folded away the most pressing child's mark stands
  beside the parent's name, in the same order a folded project reads
  (needs you, error, working, failed, running, waiting, then the rest) - so a folded family still
  says one of its children needs you. A filter that matches a child keeps its
  parent's project and opens the family.

  **A child whose parent has ended stands on its own**, at the top level of the
  folder it runs in, with "from" and the parent's name after its own in
  `fg-subtle`, because it was started to outlive its parent and the row that
  held it is gone.

  **Pressing a child's row shows it where it is on screen here.** Its tab comes
  forward if it has one in this window, otherwise its parent's does; only a
  child with neither opens a tab, and only on that press. A child that starts
  never adds a tab or a pane to the window.

## 5c. Plugin surfaces

A plugin draws inside places Floti already has and never brings chrome of its
own. **Floti draws the frame, the plugin draws the page**: the rail icon, the
panel's header, the tab, the status bar item, the palette row and every error
state are Floti's components, and the plugin's page fills the body of one of
them. That is what keeps a plugin looking like part of the window rather than
a website inside it.

- **The rail**: a plugin with a rail icon gets a group of its own under a
  hairline, after Floti's destinations and above Settings. Its icon is a mask,
  so it takes the rail's colours, at the rail's 20px, and it hides from the
  rail's menu like any other item. It is a **view**: it opens the plugin's
  panel in the sidebar.
- **The rail badge** is a count, never an alert: a 15px pill at the icon's top
  right, an `accent` hairline on `bg` with the number in 9.5px/500
  `accent-text` tabular numerals, "99+" past 99, and absent at zero. The count
  is part of the button's accessible name ("Sample, 2"). Never filled - the
  accent does not flood for a plugin either.
- **A panel** is the sidebar island with the plugin's page as its body. The
  header is Floti's: the panel's title and up to five actions as the
  standard 28px icon buttons. An action's glyph is named in the manifest from
  Floti's own set (refresh, plus, search, list, settings, external, pin, edit,
  trash, link, eye), so a plugin cannot draw a header that looks unlike every
  other one.
- **A tab** is a tab like any other: one line, the plugin's icon, the title the
  page sets. The page fills the pane's body edge to edge, as a page does.
- **A status bar item** is one plugin's single line of caption, in one of five
  tones (`neutral` in `fg-subtle`, `accent` in `accent-text`, `success`,
  `warn`, `danger`), at most 220px and truncated past it, before Floti's own
  items with a divider after the last. Pressing it opens the plugin's panel.
- **Ctrl+Shift+P** runs a plugin's commands, drawn as Quick Open is so the two
  read as one family: a 560px sheet, the field across the top with the
  command glyph in `fg-muted`, 34px rows of icon, title and - right, in
  `fg-subtle` - the plugin it belongs to, the chosen row with the
  chosen fill, and a key strip at the foot.
- **A failure says so in the plugin's own place**, never as a toast or a
  dialog. The surface becomes an `EmptyState` on `surface`: the warn glyph,
  "*Plugin* stopped" (its process ended) or "*Plugin* did not load" (it never
  answered), Floti's sentence under it, and **Reload** and **Plugin settings**.
  Every surface of one plugin shares a process, so a crash shows on all of
  them at once. The rest of the window is untouched.
- **Settings > Plugins** lists every folder added: name, version in mono, the
  folder in mono `fg-subtle`, and its state as a word - "Not loaded" in
  `danger`, "Off" neutral. Each plugin is a page of its own in Settings'
  sidebar: what went wrong first as a verdict (an unsupported `apiVersion` is
  said by name there), then its settings form drawn from the manifest's
  schema with Settings' own rows, the secrets it uses, the hosts it may reach
  and the programs and service it runs - all three in mono, because the user
  is being told exactly what this plugin can do - the tools it offers
  sessions, each name in mono with its description, under one "Allow sessions to use these tools" switch, memory and CPU, its log
  (Floti's own notes in `fg-subtle`, the plugin's lines in `fg`), and turn off,
  reload and remove. **Settings > Secrets** lists every secret by key, with its
  hosts and plugins, and never its value.
- **The secret dialog** is a modal (`Overlay`): the key glyph, "*Plugin* needs
  *key*", a password field, the hosts the value may go to and the plugins that
  may use it, with the asking plugin and its hosts ticked, then Save. It is the
  only way a value gets in, and the value never comes back out to any page.

**The primitives.** Every plugin page gets `/__floti/floti.css`, linked before
its own styles. The theme arrives as CSS variables on `<html>` - the
twenty-seven roles as `--floti-<role>` (`--floti-surface`, `--floti-fg-muted`,
`--floti-accent-soft`, ..., and the palette as `--floti-hue-blue` to
`--floti-hue-violet`), `--floti-radius`, `data-density` and `data-theme`
for light and dark - and is rewritten in place when the theme changes, so a
page never reloads for it. The page stands on `--floti-ground`: `bg` on a
computer, where it is on the plane, and `surface` on a phone, where it is a sheet.
The classes are Floti's controls by another name:

| class | is |
|---|---|
| `.floti-button` | the 28px button in outline; `data-variant="primary"` is the accent outline with `accent-text`, never a fill; `ghost`, `danger` |
| `.floti-icon-button` | a 24px icon button; `aria-pressed="true"` for a toggle that is on |
| `.floti-input`, `.floti-select`, `.floti-textarea` | the field well; `aria-invalid="true"` for a field in error |
| `.floti-list`, `.floti-row` | a list and its rows at the density's height; `aria-selected` or `aria-current` is the selected row's `accent-soft` and 2px bar |
| `.floti-chip`, `.floti-state`, `.floti-dot` | a chip carried by its tone alone, a state in a hairline outline of its tone, a 6px status dot; `data-tone` picks the tone, `data-hue="blue"` (any palette name) draws a chip or dot in that hue instead |
| `.floti-tag` | a label pill in outline; `data-tone="accent"` is `accent-soft` behind `accent-text`; `data-hue="<name>"` is a palette tag, the hue's tint behind its text |
| `.floti-bar`, `.floti-rule` | a page's bar of controls over a hairline, a divider that fades at its ends |
| `.floti-caps`, `.floti-meta`, `.floti-mono` | the caps label, secondary text, machine data |
| `.floti-empty` | the empty state, with `-icon`, `-title`, `-text` and `-actions` |

They live in the CSS layer `floti`, ordered `theme, base, floti, components,
utilities`, so a plugin's own unlayered CSS beats them and a Tailwind page's
utilities do too. A plugin may style itself however it likes; the primitives
are how it looks like Floti without trying, and the rules of §1 and
§2 - the accent never floods, mono for machine data - are already in them. The
desktop serves its typefaces after them (`plugin-runtime/faces.css`), so a page
that names no font of its own is set in Geist.

**On a phone** the page's `<html>` has `data-touch`, and the same classes take
a finger's sizes, through variables: controls, rows and a select's options are
48px high (`--floti-control`, `--floti-row-min`), a field's text is 16px, body
and control text 15px, small text 13px, caps 11px, and a glyph in a button
20px. The density setting has no effect. A bar wraps, a button's long label
takes a second line, and a pressed chip or tag keeps its look inside a 48px
target. The body keeps clear of the screen's safe area. A press shows `active`
while it lasts, and every hover rule is under `(hover: hover)`. Without the
attribute nothing in a page differs.

**Keys.** A Floti shortcut pressed inside a plugin page is forwarded to Floti if
the page did not handle it: Ctrl, Alt or Meta with a key, except the editing
keys (copy, paste, select all, undo) and AltGr. Ctrl+N and Ctrl+Shift+P work
with focus anywhere.

## 5d. The phone

The phone app (`packages/mobile`) draws with the same twenty-seven roles, quieter:
what is on a page stands on the canvas itself, with no box around it and no line
between rows. A fill says that something is the main action, chosen, held or
pressed. It is in Black until the user chooses another built-in, whatever the
phone's own light or dark is, or has it match the phone: Black in dark, Daylight
in light. `src/theme` is the only place a colour, a size or a corner of a shared
control is written; a component gets them through `makeStyles`.

- **Fills** are shares of the theme's own colours, so they follow any theme:

  | Name | Is | For |
  |---|---|---|
  | `faint` | 5.5% `fg` | a field on the page, a disabled button |
  | `plain` | 8.5% `fg` | an ordinary button, the user's own message; a press on what has no fill |
  | `strong` | 15% `fg` | the track of a switch that is off, the Enter key |
  | `pressed` | 22% `fg` | a press on an ordinary button or Enter |
  | `chosen`, `chosenPressed` | `accent-soft`, `accent-soft-hover` | the chosen tab or segment |
  | `main`, `mainPressed` | `fg`, 82% `fg`, lettered in `bg` | the one main action |
  | `sunken` | `surface-sunken` | a field on a sheet |

  Two more colours are for letters: `soft`, 82% `fg`, and `off`, 38% `fg`, for
  what is disabled. Words are fitted to the canvas by `fitWords` (§1).
- **Type** is Geist, and Geist Mono for machine data; the terminal keeps Cascadia
  Mono. hero 28 / 600 for the first run's name, large 25 / 600 for a tab's title,
  title 18 / 600 for a sheet, heading 16 / 600 for a pushed page, body 16 / 400,
  a name 16 / 500, a button 15.5 / 500, the chat 16 / 24, secondary 14.5, small 13.5,
  meta 12.5. Only a title and the name over an answer are heavier than 500, and
  nothing is in capitals. Text follows the phone's own text size.
- **Shape** is fixed: a segment and a glyph's fill 10, a key 11, a small button 12, a button
  13, a field and a tab 16, and the top of a sheet, the tab bar and the + beside it 22.
  Nothing on the phone sets it.
- **Touch.** A control that stands alone is 48 to the touch, whatever size it is
  drawn at; a glyph in a header, a key and a row of a list are never under 44. A
  button is 46 high, a small one 40 and a segment 34, with their touch area
  reaching past them; a field and a row are 52, and a row of two lines 58.
- **Icons** are one set on a grid of 20 (`components/glyphs.ts`), one line of 1.5
  at every size, with round ends. An agent's mark has its own colour.
- **Pages.** A tab has Floti's mark and its large title at the top of what
  scrolls. Any other page is pushed over the tab bar, under a bar with Back and
  its title. What a page does stands on a sheet at its foot, over the keyboard. Text
  begins 20 from the edges, or at 48 after a mark, buttons stand 16 from them,
  and content is no wider than 640.
- **A group** has its name over it in small / 500 `fg-muted`, and a count after it
  in `fg-subtle` where that says something. Its rows run from
  edge to edge of the page or the sheet, and a press fills the whole row.
- **Buttons** come in three ranks: `primary` has the main fill, an ordinary one
  the plain fill, and `quiet` is only its label. One that cannot be taken back
  is an ordinary one lettered in danger. A glyph to press is `fg-muted` with no
  fill until it is pressed.
- **The tab bar** floats at the foot of every tab with New session beside it, a +
  that only a screen reader has in words. Both are `surface-raised` with one line in `border`,
  corners of 22 and a shadow, 60 high, 10 apart, 16 from the edges of the screen
  and 4 over the space the phone keeps for its own bar, 16 where it keeps none.
  The + is 60 wide and the bar takes the rest, no further than a page's content.
  Its three tabs are equal, 48 high and 6 inside it. The current one has the
  chosen fill under its glyph and name; a warn disc on Sessions says that one
  needs the user. A list runs on behind and fades into `bg` over 32, from 16 above
  the bar, and its last row scrolls clear of the fade. The keyboard goes over it.
- **A sheet** asks before something that cannot be taken back, starts a session,
  or holds a page's menu. It is the surface with its top corners round, and Cancel
  is its last button, a quiet one. A choice from a list takes the sheet's place,
  under Back.
- **A choice of two or three** is side by side, the chosen one in the chosen
  fill and the rest without one.
- **A form** is rows of 50: the name in `fg-muted`, and at the right what is chosen,
  after where it is or what is in it in small `fg-muted`. The glyph at its end
  says what a tap does: down opens a choice, a chevron leads on, and a glass
  searches. What is only told has the same rows without a glyph.
- **Appearance** in Settings opens a sheet: each built-in theme behind a 44 by 30
  sample of its ground, text and accent, Match phone behind a half of each of its
  two, and under Accent the theme's own and the ones the desktop offers, as
  rounds of 26 with a ring around the chosen one. A choice shows at once, in an
  open plugin page and the phone's own bars too, so the sheet stays.
- **A session's state** is a mark of its own shape: a warn disc needs the user, an
  open success ring is working, an open `hue-blue` ring waits on work of its own, a
  danger cross is an error or a crash, and a closed `fg-subtle` ring is idle. Which one
  waits, and which crashed, is the desktop's rule (§5, "The session's state"). In words
  they are Needs you, Working, Waiting, Error, Crashed and Idle, the word for Waiting in
  the tone of Idle's.
  A command or a terminal whose program reports has no such mark: its terminal
  glyph takes the tone, with the word beside it ("working 40%").
- **A host is added** by the code its computer shows. The camera opens at once in
  a frame with corners of 22 that fills the page, with one line under it for what
  it read that is not a code, then Paste code and Advanced options, which is the
  SSH address. Kept from the camera, the frame says "Camera access is off" over
  Open settings, and so does the sheet that takes a picture. A phone that was
  removed has Scan a new code in Try again's place.
- **A computer's page** says at the right of Connected which way it is reached,
  `Direct` or `Through a relay`. Under what is known of it are Try again while it
  is away, Edit host and Remove host, as rows.
- **A session's row** has its program's mark with the state's under it, its name
  and title, where it runs, and at its right how long it has been in its state.
  Among those that need the user it names its computer too, in `fg-subtle`. One
  that asks to run a command of at most 200 letters and four lines shows what it
  is for and the whole command, over Allow once and Deny; a longer one, an edit
  and any other question are answered in the session, where all of it can be read.
  Only the first Allow once is the main button. A press within 500 ms of the row
  coming or being moved is not taken. One that waits on
  work of its own says `waiting 10m` where an idle one says `idle 10m`. A row whose host is
  away is at half strength and says no state: what is not live never looks live.
- **A session that crashed** stays among those that need the user, with the danger
  cross, `crashed` at the right and "Exited with code 3" in danger, until it is
  resumed on any device or dismissed on this one. Its row has no menu.
- **A plain terminal's row** stands after its computer's sessions, with the terminal
  glyph and, at its right, what its program reports, if anything; one that needs the
  user stands with the sessions that do. It says what runs in it, by the title that gave or else its name,
  or its shell at the prompt, over its folder. One that was opened on the phone and
  exited since says `exited` at the right until it has been looked at.
- **Find session**, or Find group or session, stands over the list while there is a session or a terminal. It
  keeps the rows whose name, title, folder, branch or computer holds every word
  typed.
- **A host that is away** reads Reconnecting… with a turning ring while it is
  tried, and has Try again in the ring's place once nothing has been under way
  for a second. What says so keeps its height between the two.
- **A session's header** is one row: Back, its title over its state, program and
  computer, or for a child session over the session it is of, Chat and Terminal as two glyphs, and its menu. A command has no chat
  and no such choice.
- **A plain terminal's page** is a session's terminal with its name over its folder
  and computer, and no chat, strip or message box. Its menu has Close terminal,
  which asks first only while something runs in it.
- **New session** has Session and Terminal side by side at its top. A terminal has
  the computer, the folder and the shell, which is the computer's own choice until
  another is made.
- **A session's pages** lie side by side: the session at the top of its family,
  each child session with what it started, its commands, the files, terminals,
  shared web pages and other sessions that were opened beside them on any device,
  then the artifacts they made, the oldest first. Each is the page it is anywhere else, and a session's has
  its own chat, terminal, draft and place in the text. A swipe goes to the next: on
  the header, on the strip, and on a page wherever nothing scrolls sideways, as a
  terminal, a wide table, a code block and an artifact do. The screen's edges are
  left to the system's back, which leaves the session. The page on show and one
  at each side are there, and no more. Header, strip and message box keep their
  place while the pages move under them, the box dimmed until one rests, and one
  hairline stands between two pages.
- **The strip** is one line of 46 on the top edge of the sheet at a page's foot,
  over the keys in a terminal and over the message box in a chat. It is there while
  there is more than one page, or the session's own agent runs something in the
  background. Folded it says which page of how many is on show, who works, and who
  needs the user or has an error. A tap unfolds it over the keys, up to 55% of the
  screen, into a line of 44 for each page: mark, name, state or kind, since when,
  a child's line one step in. The one on show stands on the plain fill with
  Viewing in the chevron's place; any other opens its page. A command that a
  session's row could show whole is answered there with Allow once and Deny, and
  anything else in its session. Two or more child sessions that are idle and not on
  show fold into one line. What the agent runs itself comes last, with the terminal
  glyph or the agent's mark, and opens nothing. While the host is away it is at half
  strength and says no state. The terminal slides up under the unfolded lines, and no
  program is resized for them. Back folds it. On an ended session's page it is
  over how the session ended.
- **An artifact's page** beside a session has its name over who made it, then a row
  with its version, which opens the others, and Ask for changes as a quiet button.
  Its foot is the strip alone.
- **A file's page** has its name over whose it is, then its path in mono `fg-muted`
  and its text in mono with the lines' numbers, long lines wrapped; Markdown is set
  as an answer is, and a folder lists what is in it. A shared web page's has its
  link and Open. The foot of both is the strip alone.
- **Groups** come first in the list, while there is one or one can be made, with
  their count and a plus. A group's row has the group glyph, its name over its
  sessions' names, Needs you at the right when one of them does, and a chevron. The
  plus opens a sheet with a name and the running sessions to pick. A held row opens
  its menu, with Rename and Remove group, which asks nothing first as it ends no
  session. The search finds groups too.
- **An open group** is the pages of each of its sessions, one session after another,
  then those of the group's own. A session's header has the group's name before its
  program. In the strip a hairline stands between two sessions' lines, and a line
  goes down from a session's mark along those under it. A session's menu has the
  group's in a line of its own.
- **A session that has ended** keeps its chat and its terminal, with a sheet at the
  foot of both in place of the message box and the keys. It says Session ended,
  Session stopped, or after a danger cross Session crashed and its exit code, over
  Resume, the main button. A crashed one has Dismiss beside it. Resume goes on in
  the same page, and what was in the message box, or did not reach the session, is
  in the new one's. The terminal shows the last lines the host has where the phone
  did not follow the session to its end.
- **The chat** stands on the canvas and fades out under the header. An answer has
  its program's mark, name and time over it in secondary / 600 and small, once for
  answers that go straight on from another, and is set in chat 16 / 24. What the
  user says is at the right on the plain fill, corner 18, with no edge. Code stands
  on the faint fill, and a table has only the hairlines between its rows. While the
  session works, its open success ring turns under the last row, with how long.
- **What the agent did** is a line of its own with no box: a 16 glyph in the column
  of marks, what was done in `fg-muted`, on what in `fg` / 500, and a chevron at the
  right. A line is 44 high and a press fills it, corner 11, 10 past the text at each
  side. Lines stand together, close to what was said before them. One that runs has
  the success ring and one that failed the danger cross. It opens in place under its
  words: a thought in secondary, an output in mono 12, a run's calls as lines of
  their own.
- **The message box** is one field on a sheet at the foot of the chat, over the
  keyboard: 52 high, corner 16, with Send in it at the right, 40 and corner 10.
  Empty, it names its session in one line, and it sends only while that page is on show. `/`
  for commands and skills stands in it at the left as a plain glyph. The text grows
  upward while the glyphs stay on its last line. What stands over the box, from the
  agent's question to the pictures that go along, is on the same sheet with no box
  of its own. Send has the main fill once there is something to send, and the plain
  one while the agent asks, as the answer is then the one main action. A text shows
  at once as the user's bubble with where it stands under it: Queued with Cancel,
  then Sent, until the conversation has it. One that may not have been sent says
  so, and only the user sends it again. While the agent asks, a line over the box
  says what and opens the terminal, or a prompt's card is there. While it works,
  Stop stands at Send's left, its glyph in danger. Send never moves. `/` is there
  only while the box is empty, as a command starts a message. It lists what the
  session takes over the box, in the order its host gives, each name in mono with
  one line of description. A command that opens a screen shows the terminal once it
  is sent.
- **Pictures that go with a message** come from a glyph beside `/`, there
  only where the session takes them, whose sheet has Photos, Paste while the
  clipboard has a picture, and Camera. They stand over the box as 72 tiles, each
  with a 24 round to take it out, and go with the text or without. On their way
  the bubble's pictures stand under it with Sending and Cancel. One that was not
  sent puts them and the text back in the box, under a line in danger that says
  why, or stays in the chat under that line where the session has ended.
- **Pictures in the chat** stand under what they came with, whether that is open
  or not: thumbnails 132 high in the picture's own shape, 56 to 240 wide, in a
  row that scrolls sideways. Its box is there before the picture, so
  nothing moves when it comes. One that cannot be shown has the reason in the
  box. A tap opens it on a page of its own, whole on
  Black in every theme, under Close and
  its place in the row: a pinch or a double tap looks closer, and a swipe goes
  to the next.
- **A prompt's card** is not a box: a warn disc and who wants to run or edit what,
  the command under it in mono, then Allow once as the main button and Deny as an
  ordinary one, narrower. An edit's diff stands on the sunken fill. A command or
  diff higher than its room has a down mark in it until its end is in sight.
  With the keyboard up only the heading, the command or path and the buttons
  stay. Once answered it is one line in the chat, kept on the phone. One the phone
  cannot answer has Open terminal in their place.
- **An edit** is a line of its own in the chat: a pencil, what was done, the path
  and the counts. It opens onto each file's diff, on one faint fill: one column of
  line numbers, the sign, then the line, which wraps. Added and removed lines stand
  on success and danger at 11%.
- **The to-do list** stands where its turn first wrote it, changed in place, under
  its name and count: a tick and struck through when done, the open success ring for
  the one under way, and the thin closed ring for the rest.
- **The terminal** opens with its text at a size to read, 12.5 until a pinch
  makes it another, from the left and at the end of what is written, and is
  dragged for the rest, along one axis at a time. A double tap or a pinch shows
  the whole width, and a double tap goes back. On Android the phone draws it
  itself: the text is drawn at its size and never scaled, history scrolls and
  flings as any list of the phone's does, and one that is come back to is where
  it was left. A full-screen program keeps its history itself, and its text
  scrolls the same way: the phone keeps the rows the program has shown and has it
  show the next ones ahead of the finger. No row is drawn bare: the text waits at
  the last there is, and at its first and its last row it does not move. One that
  does not take the mouse, such as an editor, gets an arrow key for each row the
  finger goes. The session has the phone's size while its terminal is open, and
  its own again after. An iPhone has it on a web page.
  On Android holding the text selects a word, and the finger goes on from there,
  past the top or the foot too, where the text scrolls under it. The selection
  has the theme's colour, the phone's own handles in the cursor's, and the
  phone's own bar: Copy, Select all, Paste. What is written meanwhile moves
  nothing, in a full-screen program either. A tap elsewhere, Back or a key lets
  go of it. A tap on a web address opens that; other addresses are text.
  Any other tap opens the keyboard. The terminal slides up under it as far
  as its cursor and last line need, and keeps its size; a full-screen program is
  resized, once. The cursor is solid while the terminal is typed in and hollow
  otherwise. Its ground runs on under the round corners of the sheet at the foot,
  which goes behind the phone's own bar and stands on the keyboard while that is
  open. Alone in the app the terminal turns with the phone: on its side the keys
  are in one row, and the keyboard goes over them. A screen reader has its rows one by one.
- **A localhost link** opens the page in the phone's browser over the app, its bar
  in `surface`. Over 400 ms on its way, "Opening port 5173…" floats under the
  header, and one line in its place for 5 seconds says why a page did not open:
  "No session serves port 5173", "studio isn’t connected". A tap takes it away.
- **The terminal's keys** are two rows of eight on that sheet, 48 to the touch,
  with no box at rest. The first is 1, 2, 3, y, n and esc in `fg`, which answer a
  prompt, and Enter, two columns wide in the strong fill. The second is the
  user's own in `soft`, six at a time in pages that snap, so that no key is ever
  cut, with a dot for each page under them where there are several. The last of
  them opens the sheet they are arranged on. Two keys are fixed at the right: the
  arrows, held and slid with a light tap for each step, their glyph following the
  finger by 4, and a pencil for the chat's message box, which takes the keys'
  place until a message is sent; a command has none. A press has the plain fill in
  corners of 11. Ctrl, Alt and Shift stand in the main fill while they are down
  for the next key, with a bar of 14 by 2 under the word when a double tap locked
  them. An iPhone has one row of keys under its terminal, and a Fit to phone
  switch.
- **The Plugins tab** lists the pages plugins mark for a phone, under their
  host. A row has the plugin's icon, the page's name over the plugin's unless
  they are the same, and its count at the right. A host that is away has its
  rows lettered in `off`, and they still open. What the tab is for
  is said only while it is empty.
- **A plugin's page** is a sheet of `surface` from 6 under Floti's header to the
  foot of the screen, its top corners 22. The header says "Plugin · Host" and has
  at most two of the page's own actions; more go in its menu, over Reload page and
  Add to home screen. Until the page has painted, the empty sheet is there, with a
  spinner once it is late. It has the roles as `fitWords` leaves them, and is set
  in Geist where it names no font of its own. One opened from the phone's copy
  stands under the line that its host is away, which says so. A page that stopped
  or did not load says which, with Reload.
- **What a plugin asks for** is a sheet in Floti's words, with the plugin's icon
  before its title: a session with its name, host, folder, program and first
  message, or a secret with where it may be sent. Closing it is a no. Start and
  Save take no press in the first 500 ms.
- **A switch** is a track of 46 by 28 with a knob of 20: the strong fill with an
  `fg-muted` knob, and on, the accent with an `accent-fg` knob. Where the system
  stands in the way of what it turns on, it stays on, and one line under it says
  so in warn, then what a tap does in accent: "Blocked in Android settings. Open
  settings".
- **A notification** is a conversation titled with the session, the agent by its
  name and mark, saying its last message, or in full what it asks. Finished has
  Reply and Only when it needs me, which has the session tell no more than that.
  A crash is one that needs the user: "Crashed with exit code 3".
  Needs you has Allow and Deny where the prompt takes those answers, and Open
  terminal where it does not. A text that was cut ends in "…", and one that asks
  then says "Too long to show in full." and has no Allow. The user's answer goes
  in it as theirs, and below it Floti says "Sending", "Sent", "Allowed", "Denied",
  "Changed" or "Not sent." and why. A session has one at most, and beside it one
  for what its agent wrote to the user itself, whole, with Reply, which stays
  until the session is opened or the agent writes again. A computer's are one
  group; its name is beside the agent's where the phone has more than one, "Claude
  Code · studio".
- **How much of a session is told** is Every response, Only when it needs me or
  Off, chosen in the session's menu, which says what it is now and marks the default. Each computer's default is a row under the
  switch in Settings, and opens a sheet with the levels, a line on sessions that
  another session started, and Notify my phone while I use a computer. A host
  without levels has none of it.
- **Motion** is 180 ms in place and 320 ms for a page or a sheet, on one curve
  (.2, .8, .2, 1), in transform and opacity only, and none for a user who
  asked the phone for less.

## 6. Foreign-ground islands

Two islands host content Floti does not own: the terminal and the embedded
document/artifact viewer. A QR code's ground is fixed for the same reason. The rule:
**the chrome is themed; the content's colours are its own.** A plugin page is not
foreign ground: it is drawn in the theme's tokens and follows them live (§5c).

- The terminal's **ground, text, cursor and selection** follow a dark theme
  (`terminalLook`): the ground is `bg`, so it meets the pane without a seam, or
  `surface-sunken` where the terminal's dimmest colour does not hold 2.9:1 on it.
  Where neither does, and on a light theme, it keeps `#11121A`, which every
  terminal's colours are made for. `bg-terminal` is whichever is drawn, and it
  fills a pane's body edge to edge under the strip and crumb. What Floti draws on
  that ground itself is `text-terminal-fg`, `text-terminal-muted`,
  `bg-terminal-field` and `border-terminal-line`, which hold in every theme.
- Its **sixteen colours** are fixed in every theme: `THEME` in
  `renderer/terminal.ts` is asserted by the fidelity checks, so terminal colours
  are deliberately not a setting and no theme can carry them. What *is* settable
  is font, size, text smoothing, cursor and scrollback, and the settings pane's
  preview well paints those on the terminal's own ground, so the preview is the
  pane.
- A **shell pane's header** is themed chrome on that fixed ground: the caps
  label, the running executable in mono at `#9397ab`, and a select in the
  standard shape. Foreign ground governs the content, not the furniture
  around it.
- A **QR code** is black on white in every theme (`bg-qr-ground`, `text-qr-ink`),
  with its four light modules of margin, because a phone's camera expects it so.
  A module is a whole number of pixels.
- A rendered document or artifact paints whatever ground it declares; never
  invert it, never theme it.
- The hairline edge and the island radius are what make a foreign surface
  belong; the sandbox strip marks the seam.

## 7. Do / Don't

Do:

- One plane, and one line between two things that stand on it
- One main button in view; every other action ordinary or quiet
- The shared component of §4 before an element of your own
- A mark's shape as well as its colour for a state
- Mono for machine data: paths, branches, hashes, costs, sizes
- Two-line rows in a pane's list: name above, facts below, counts pinned right
- One line per project and per session in the sidebar tree, so a session sits
  right under the project it runs in
- One line per tab; what told tabs apart on a second line is on the crumb row
- Tabular numerals everywhere a number can change

Don't:

- No outline on a button, a tag or a segmented control
- No fill on a control at rest that is not main, ordinary, chosen or held
- No box round a page, a section or a group of settings
- No accent fill but a switch that is on and a ticked checkbox
- No shadow on anything but what floats
- No share of a colour written in a component (`bg-fg/10`): name it in `theme.css`
- No hand-written backdrop - a modal is `Overlay`, and `no-raw-overlay` says so
- No capitals as a style, and no weight past 500 but a title's and a heading's 600
- No solid status badges
- No theming what is inside a foreign ground - a program's sixteen colours and an
  embedded document keep their own
- No raw hex in components; tokens only
- No palette hue for a status, a selection or emphasis, and no stored colour
  value for a thing - store the hue's name
- No literal radius or gutter (`rounded-[5px]`, `gap-2` between panes) -
  the shape settings cannot reach a number written at the call site
