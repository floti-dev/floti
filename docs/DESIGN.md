# Floti design system - "Quiet"

Every surface in Floti follows this system, and this file is the authority on
it. If a change cannot be expressed in these tokens and rules, the change is
wrong or this file needs a deliberate amendment - not a one-off exception.

What a surface looks like comes down to five rules:

- **Cards on a canvas.** The sidebar and each panel is a card with round
  corners and one thin line, a small even gap from the next. The rail and the
  bars stand on the canvas, a step darker, with no box. Nothing inside a card
  has a box round it.
- **At rest a control is only its label or its icon.** A fill says main,
  chosen, held or under the pointer. No button has an outline.
- **One main action in view**, filled in the text colour.
- **What floats is drawn apart**: a menu, a tooltip, a toast and a dialog have
  one line, round corners and the shadow, and nothing else has a shadow.
- **The accent marks and never floods.** Colour is left to status.

The shell is a rail of destinations, a sidebar that is the groups and the
sessions, and one session's panels across the rest, split any way, each
under a header that says what it is and whose (§5b).

Components only ever use the semantic utilities (`bg-surface`, `bg-fill`,
`text-fg-muted`, `rounded-well`, ...), exposed to Tailwind via `@theme inline`
in `packages/ui/src/styles/theme.css`, and the shared controls of §4. No raw hex
values in components, with one deliberate exception noted under "Foreign-ground
islands". A theme's colour drawn *as data* - the Appearance pane's swatches - is
not a raw hex: it is a value core parsed and re-spelled, set as an inline style.

## 1. Themes

A theme is twenty-eight colour roles and nothing else: twenty for grounds,
edges, text, accent and status, and the eight hues of the categorical palette. Same roles in every theme,
so every component maps 1:1 whichever is on screen. Themes are **data**, not
CSS: the four built-ins are `BUILTIN_THEMES` in `core/theme/themes.ts`, a
user's are JSON files, and the renderer paints the one on screen onto `<html>`
as `--floti-*` custom properties before React's first frame. `theme.css`
declares no palette at all; a second copy of the default there would be the
copy that drifts.

| Role            | Token / utility     | Nocturne (dark)        | Graphite (dark)        | Black (dark)           | Daylight (light)       |
| --------------- | ------------------- | ---------------------- | ---------------------- | ---------------------- | ---------------------- |
| card            | `bg`                | `#12131F`              | `#25282E`              | `#0B0B0B`              | `#E6E8EE`              |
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
| message         | `message`           | `#322F4E`              | `#374860`              | `#263445`              | `#C8C6E4`              |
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
- **Graphite** inverts the elevation: a card is *lighter* than `surface`. A
  component that assumes a sheet is lighter than a card is wrong in Graphite
  and nowhere else, which is why a UI change is looked at in Graphite too.
- **Daylight** is the light one: grey cards with white sheets over them.

The canvas is no role of a theme: `canvasOf` makes it from `bg`, 11 of 255 darker
in each channel, so a theme file written before there were cards has one too. It is
`bg-canvas` in a component. In Black that is black itself.

Words stand on a card and on the canvas, which a theme file is not checked for, so
`resolveTheme` passes every theme through `fitWords`: each word role moves toward
`fg` until it holds 4.5:1 on the canvas, a card, the surface and the raised ground.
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
| `bg-surface` | the ground of whatever this is in | a page, a dialog's body: the card, the sheet or the popup |
| `bg-surface-sunken` | a field on that ground | 5.5% `fg` on a card, `surface-sunken` on a sheet and a popup |
| `bg-diff-added`, `bg-diff-removed` | 11% `success`, 11% `danger` | the lines of a diff |
| `bg-notice-warn`, `bg-notice-danger` | 11% `warn`, 11% `danger` | the ground of a sentence that warns or says what failed |

`bg-hover` and `bg-active` are `fill-faint` and `fill`. The theme's own `hover`,
`active` and `border-strong` are what a plugin's page is given.

Letters are `text-fg`; `text-fg-muted` for what is secondary; `text-fg-subtle`
for a time, a count or a hint, and never on a fill, where it is `text-fg-muted`;
`text-soft` (82% `fg`) for code; `text-off` (38% `fg`) for what is disabled.
A link, and the letters a search matched, are `text-accent-text`.

**The accent marks and never floods.** It is the track of a switch that is on, a
ticked checkbox, the tick in a menu, the line round a field being written in, the
focus ring, the text cursor and a drop preview's edge. Area fills come only from
`accent-soft`, and from `message`, which is the ground of what the user says in a
chat and of nothing else. `accent-fg` is what stands on a solid accent, the knob and the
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

**What the user says is on a tint of the accent**, `message`: 25% of it over a card,
stronger than `accent-soft`, so a message is
no chosen row. An accent without a hue, as Black's, leaves it to `hue-blue`. A theme
file may name it. Your chat messages in Appearance (`messageColor`) sets it to grey, the
weight of `fill`, or to one of the accents. Text, links and code in a message hold
4.5:1.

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
| `text-chat` | 14.5 / 400, line 22 | what is said in a session's chat, and its message box |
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

## 3. The canvas and its cards

The window paints the canvas. The title bar, the rail and the status bar
stand on it, with no ground and no line of their own.

**The sidebar and each panel is a card**, one panel alone too, and so is a page
drawn over the panels (Settings, Artifacts, a project, an agent, History). A card is the
utility `card`: `bg`, one line in `border` and round corners, with the same gap to
its neighbours and to the window's right edge. The line is thin because the step
from the canvas already shows the edge.

**What is in a card follows its corners.** A terminal, an artifact's frame, a
plugin's page and a drop target are cut to `rounded-card-in`, the corner inside the
line, by the card or by `pane-body`. A web page is a native view that no CSS
reaches: the hole it stands in has `rounded-card-in`, its computed corner goes to
main with its place, and main gives the view and its still the same one. A page
with the whole screen has square corners.

**A page in a card draws no box.** The card is the box, so every page (a
conversation, settings, a project, the browser) goes to its edges. Its bar is a row
under the header with no line of its own; a list beside its detail is split by the
list's right edge; a long page such as Settings is sections, each with its heading,
set apart by space or by an `.island-rule`. A filled block stays for what is a thing
in itself - a theme to pick, a notice - never as the way a page groups its parts.
`lib/page.ts` holds the bar and the list edge.

**With `Panel spacing` at 0 they are joined**: no corners and no line round
them, and one line in `border` parts each from the next. `<html>` says which in
`data-panes`, and a component draws the difference with the `joined:` and `apart:`
variants. Everything inside a card is the same in both.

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

- **Gap** (`paneGap`, 0-12px, default **6**) - `--floti-gap`, the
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
  | `rounded-card` | 1.25, and 0 with no gap | 10 | a panel and the sidebar |
  | `rounded-card-in` | the card's, less its line | 9 | what reaches a card's corner |

  Tailwind's own `rounded` and `rounded-xs` to `rounded-xl` are folded onto the
  same shares. `rounded-full` is for a mark, a swatch and a switch.

  A literal radius (`rounded-[5px]`) is a corner the setting cannot reach and
  is not used.

  The window's own corner is Windows 11's to draw, and DWM offers square, 4px
  and 8px and nothing between. Floti asks for 4px (`main/corners.ts`), and it does
  not follow the setting. The window's
  1px edge is the theme's `border` composited over the canvas (`main/chrome.ts`), so
  it is a hairline like every other rather than the OS accent colour.
- **Density** (`comfortable` / `compact`) - `--floti-row-y` (a list row's
  vertical padding, `py-row`: 6px / 3px), `--floti-line` (one line of the
  sidebar tree, `h-line`: 30px / 26px) and `--floti-strip` (a strip and a
  list's header, `h-strip`: 44px / 36px). Text size and controls' own padding never change
  with it; density is how tightly the repeated things pack, not a zoom.

**One shadow**, `--floti-shadow`, on what floats. Nothing on the canvas has one, a card neither.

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

A toast that only tells something ("Resumed 5 sessions.") goes by itself after
six seconds, and stays while the pointer is on it (`LineToast`). One that says
something failed, or that offers a button, stays until it is closed.

What was done without asking has a toast with **Undo** (`UndoToast`). Each has
its own, one over the other with the newest at the bottom, so a change never
takes away the Undo of the one before it. Only a toast about the same settings
takes the place of the last, and one with **Show** that of the last with Show.
After an agent arranges panels it names at most four steps, a line each, with
"3 more" under them.
A session that was ended has **Resume**, and what cannot be undone no button.
A stack taller than the window scrolls.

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
| Icon button | `IconButton` (`iconButtonClass`) | an action with an icon everybody knows; `md` in a header, `sm` in a strip, `row` in a row or a bar, `xs` in a tree; `aria-pressed` for a toggle, `open` while its menu is up |
| Choice of two to four | `Segmented` (`SEGMENT_ON`, `SEGMENT_OFF`) | all the answers fit side by side |
| Choice of more | `Select` in Settings, `Picker` elsewhere, `Menu` where the list leaves its pane | one of a list |
| A model | `ModelPicker` | wherever one is chosen: New session, a profile, a role |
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
| Talking in place of typing | `TalkMic`, with `TalkWave` beside it | a message box (`md`), a terminal's header (`sm`) |
| A menu | `Menu` | commands, or a choice, from a control or a right-click |
| A few words about a control | `title`; `Tooltip` | `Tooltip` where there is a shortcut or a second line to draw |
| What a link in a note opens | `useLinkCard` | a `popup` under the link after a tooltip's delay: a note's title and first lines as they are drawn, another file's path in mono; a web page stands down for it |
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
  over a web page's native view - which is fine for a select inside a pane,
  whose list opens in that pane.
- **Model picker** (`ModelPicker`): a select's field, whose list is a `popup`
  of our own, since it is searched. Default comes first, then **Favorites**, each
  with its provider at the right, then a group for each provider under a
  section label, its models without the provider's part of their id. The search
  at the top finds by every word typed, and its last row, "Use …", takes the
  text as it is. The list is as tall as what it
  shows and stays on the side of the field it opened on. Up to eight
  models of one provider are a plain list with no search and no groups, and
  **Other…** at its end brings the search up. For a program a provider is
  connected in (OpenCode), the last row, under a line, is **Connect a
  provider**: it closes the list and opens the program's own sign-in in a
  terminal. It is offered where that terminal costs nothing being edited (New
  session and a role's page), not in the profile editor, nor on the phone. The arrows, a letter, Space and
  Enter open it, but for New session, where Enter starts; Escape closes it and
  not its dialog. With two providers or more, Local among them, each provider's
  name is a row (`text-label`, its count in `text-meta` at the right, no arrow)
  that opens and closes its models; Default and Favorites never fold. It opens
  with the providers of eight models or fewer and the chosen model's open, and
  keeps what is opened or closed until it closes. Something typed searches every
  provider and shows what is found, under plain names. The arrows reach a
  provider's row, Enter opens and closes it, Right opens, Left closes, and Left
  on a model goes to its row; a screen reader hears open or closed. The phone has
  the same rows in the sheet
  (`packages/core/src/models/modelList.ts`). For several models (`ModelsPicker`) it
  has no Default row, stays open while they are chosen, and the field shows
  the one chosen or how many. A program that runs on local models has them
  after its own, under **Local**, each with where it would run at the right
  ("Fits your card", "Partly in memory", "Too big") or the server of the user's
  that has it ("Ollama"), or "Looking…" before the
  host's first look; the program's own then stand under **Account** where they
  had no heading, and the list is searched. Until llama.cpp is there, choosing
  one of a file opens the Local models page, but in the profile editor, where the field
  says so instead. `ModelsPicker` offers none. The phone's row has the model's
  size in mono after where it would run, and as it has no Local models page, a
  local model chosen before llama.cpp says to set it up on the computer.
- **List in a field** (`ListWell`): a role's rules, a Pi extension. A field
  whose items are small filled chips, each with a cross, then a place to type
  the next, taken on Enter or on leaving it. Backspace in an empty one takes
  the last away.
- **Pi options** (`PiOptionFields`): a profile's and a role's extensions,
  tools and models to cycle, where Pi is the program. They are folded under
  one section label, which starts unfolded only where one of them is set.
- **Menu** (`Menu.tsx`): a list that drops from a control or opens at the
  pointer - a panel's More, the rail's right-click, the tabs a row has no room for. A `popup` with 6px of padding; rows 32px, `text-body`, `fill` under the
  pointer or the keys, a tick column only where something is ticked. Arrows, Home and End,
  type-ahead, Enter, Escape; focus moves in once it is placed and goes back to
  the control that opened it. The menu of a right click on text (`ofField`)
  leaves the keyboard in the field, where its commands act. **It is an overlay while open** (`lib/overlay.ts`),
  so a web page's native view stands down for it as it does for a dialog -
  leaving a still of the page where it was, so the menu opens over the page
  rather than over a hole - and it is portalled to the body and kept 8px inside the window, so neither
  the sidebar's clip nor the window's edge cuts it off. The browser bar's own
  menus (More, Share) are the exception: drawn in the browser's menu layer,
  over the live page, with the same recipe and placement and no still
  ([ARCHITECTURE.md](ARCHITECTURE.md#browser-pane)).
- **Microphone** (`TalkMic`, `TalkWave`): an icon button. While Floti listens it
  has the main fill, as Send has none then, and the wave stands before it: a cross that throws
  away what was said, the bars, as loud as the voice, and the time. After that the
  bars rest and it says Writing until the words are there. While Speech dictation
  downloads, a ring round the microphone shows how far it is. What it has to say, the
  offer to download with its size or what went wrong, is a `popup` 300 wide at the
  microphone. Trouble leaves the keyboard where it was and goes with the next
  key. Words that went nowhere stay with Copy and a cross, and are a toast with
  Copy once the popup closes. Where the computer cannot listen there is no microphone.
- **What was cleaned up in a dictation** (`Underlined`): in the message box what
  differs from what was said has a dotted line under it in `fg-muted`, until the
  text is edited or sent. A terminal shows nothing.
- **Turning on what has a download** (`TurnOnDialog`, `TurnOffDialog`): the size is in
  the line under the switch, and how far the download is while it runs, also where newer files come and dictation works meanwhile. Turning it on
  asks first, with the size, Download and Cancel, unless it is here already. Turning it
  off asks whether to remove what is here, without a size, as what is made of the download
  is larger than it: Remove or Keep.
  Closing the dialog changes nothing.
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
- **No description where the label is enough.** "After a crash" has none.
- **A description says the one thing needed to choose**, in one short
  sentence: "Off, sessions can open every site the browser can."
- **A subheader never repeats its header.** A group of tools has no line saying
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
  "No sessions yet".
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
  profile's pin, and a project's in the launcher. Both wear the same rules:

  - **Hidden at rest, revealed by `group-hover` on the row** (and by
    `focus-visible`, so it is reachable from the keyboard). A list of a dozen
    rows still reads as a column of names.
  - **Revealed by opacity, never by mounting.** A control that only exists in
    the DOM under the pointer is one no keyboard reaches.
  - **Nothing on the row moves when it appears.** In a two-line list the row
    holds a gutter open for it.
  - It carries **no `title`**; the row's own tooltip is the only one.
    `aria-label` says what it does.

  **The launcher's project rows carry three more**: start a session here, the
  project's page and its files, beside the pin, drawn while the row is
  highlighted or under the pointer. The launcher is where a project is found, so
  what can be done with one is there.
- **Program marks**: a session names the program it runs on by that program's brand
  mark (`BackendIcon`), and its panel's header says the name beside it: in that
  header, on its capsule, on its row in the sidebar, its Details and History, and
  on every launcher's choice of program. Claude Code's and Antigravity's are in their own colours, moved
  toward `fg` on a theme where they would not hold 3:1 (`programMarks`), and
  Codex's and Pi's, which are black or white, in `fg`. Text around a mark never
  colours it, but a row that is dimmed whole dims it too, and on a main button it
  takes the label's colour. A program with no mark gets the generic agent icon,
  in the colour of the text around it.
- **Diff rows**: two line-number gutters, a sign column, then the line. The left
  gutter is where a line was and the right is where it is, so an added line has
  no left number and a removed one has no right. The row carries the tone as an
  tint (`bg-diff-added`, `bg-diff-removed`) and the sign carries it as
  text; context rows have no tint at all and sit at `fg-muted`, so the eye counts
  the tinted ones. Gutters and signs are `select-none` - a copied diff has to
  come out as code. Hunk headers sit on `bg-surface-sunken` with the text
  starting at the line column, which is what makes them read as a break in the
  file rather than as another line of it. Lines **wrap**; a horizontal scrollbar
  per file turns reading a diff into operating one.
- **Facts** (`Facts`): what is known of a session or of what a panel shows
  stands on one line, each fact apart by space alone, 12px of it: no dot, bar or
  other mark between them. One that is not known is left out, never "Unknown".
  An icon may stand before one, as the branch's does. Where there is no room the
  longest is cut first, and all of them are in the line's title. A tooltip and
  an accessible name, which have no space to draw, part them by commas.
- **A panel's header** (`PanelHeader`): two lines over the panel, 12px taller
  than a strip, with a line under it. From the left: the grip it is dragged by,
  Back and Forward where its contents are replaced (dim with nowhere to go, and
  not in a session, a command or a terminal), the mark of what it is, its name in `text-heading`, and under the name one
  line in `text-secondary` - the state's mark, "Needs you", "Error", "Failed"
  or "Lost" where there is one, `Public` in `warn` on an artifact anybody can open, whose it is ("from CI cache"), then its facts.
  **A session's header is its name with its state beside it**, on one line: the
  mark, "Needs you" and its like, and a reported error's message. Whose it is,
  its agent, project, branch, role and host are in its title.

  **Nothing is said twice.** A fact that equals the name or whose it is, or that
  stands in the line already, is left out, whatever its case (`saidOnce`). A
  file's line is `Not saved`, its project, its folder there, its host and its
  changes since the last commit; its view has no line of its own over it.

  A terminal has the microphone first at the right, with the wave before it while
  Floti listens. In a header too narrow for the wave only the cross and the
  microphone are left.

  At the right are the panel's own actions, then the ways its thing can be shown
  where there are several (a note's Preview, Source and Edit, a `Segmented`;
  below 480px a menu, below 190px rows of the panel's menu), then what every
  panel has: Keep,
  while it stands in the reused spot, **Open beside** (the picker below), Float, Minimize and Zoom while there is
  another panel, a menu with Minimize others and what only its kind does, and the
  cross.

  The panel with the keyboard has its header on `fill-faint`, its icons in `fg`
  and a 3px `accent` mark at its left edge. A panel alone has no mark: nothing
  has to say which one the keyboard means.

  To a screen reader a panel is a region named by its name, what tells it from
  another of that name ("terminal 2", "Trackr page") and its state, and the one
  with the keyboard is the current one. A divider is named by what it parts.

  It measures itself and not the window. Below 480px an action's label goes,
  and below 380px everything but its own actions, Minimize and the cross goes
  into one menu. Below 190px, which only a window taken in leads to, those go into the
  menu too, first, and the grip, the arrows and the icon go: the name, Minimize, the menu
  and the cross are left. What an action opens hangs from the menu's button then. A double click
  on a session's name renames it in place, and so does Rename in its menu.
- **A panel's tabs** (`PanelTabs`): a 37px row in the header, under its two
  lines, there from two things on. The header above is of the tab in front. A tab
  is 30px at `rounded-raised` with its icon and its name in `text-body`: `bg-chosen`
  in front, `fg-muted` behind, `fill` under the pointer. The one the next thing
  opened replaces has its name in italics. A tab shows its cross under the
  pointer. Those that do not fit are in a menu at the row's end, "+3", which
  lists every tab and says which is replaced next and which are kept; the one in
  front is always in the row. A tab dragged out is a panel, and a panel let go on
  another's header, where it says "Add as a tab", is a tab there. Sessions,
  commands and terminals are never tabs.
- **A page's header** (`PageHeader`) is as tall: the page's icon, its name, a
  line of facts and a cross that goes back to the panels.
- **The session's state.** A session carries a mark (`StateMark`), and it says two different kinds of thing: what Floti knows about
  the process, and what the session says about itself. Claude Code publishes its
  own status for every live session, and putting it beside each name is the
  difference between a list of six sessions and one that says which is waiting
  on you.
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
  where it has a conversation. Resume brings that back in the same panel. A refusal takes the place of how long it ran, in
  `danger`. "Sized for another device" goes when the session ends.

  **`pending` is a session that goes on by itself.** Its agent or its
  agent's records say a background task runs (`shell`), or a session or command it started, at any depth, runs,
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
  "failed". Only a program's own report says `error`; Claude Code's
  records never do.

  Four decisions in that table are deliberate.

  **`waiting` is the only filled mark.** It takes `warn`, the attention tone, and
  is the one state a person needs to be pulled back to. It outranks nothing and is
  outranked by nothing - a session either is blocked on you or is not.

  **An open ring says something runs**: the session itself in `success`, or in
  `hue-blue` only what it started. "Done" and "something of it still runs" are two
  answers to one question - can I end this - so `pending` has a colour of
  its own and not another grey, and must never read as more urgent than `waiting`.

  **`running` and `idle` paint identically, on purpose.** `running` is the state
  for a session that is alive and is saying nothing - the first second of every
  session, a status this build does not recognise, a registry that could not be
  read. All three are "Floti has nothing to add", so a renamed status in a future
  CLI degrades to a session at rest rather than to a guess - the rule every figure
  Floti shows follows: paint nothing rather than a wrong answer.

  The session's own sentence for *why* it is waiting goes in the row's hover
  hint. It is the CLI's string, carried verbatim.

  **The mark is painted in four places** - a panel's header, a capsule, the
  sidebar's session rows and a session's Details - so the tones live in
  `ui/src/lib/sessionstate.ts` rather than in any one of them: the surfaces
  legitimately differ in geometry, and what must not differ is the tone.

  **`waiting` is said at the scale of the window too.** The rail's Sessions icon
  wears an 8px `warn` disc, and the status bar's "needs you" is a button that
  shows the next one: whether anything at all, and how many.
- **A session's Details** (`SessionDetails`): a dialog from **Details** in its
  menu, on its panel and on its row in the sidebar, for a running session, an
  ended one and one outside Floti. From the top: its state's mark and name, its
  folder, process, start and conversation; how it was launched; its ports, each
  with Open in browser where it is on another computer; its processes; and its
  command line last, which can be long. A background session has Open and Stop.

  **One Floti did not start has fewer facts**, and no ports or processes: what is
  not knowable has no line.

  **Machine data is mono and the sentences are not.** A process name, a pid, a
  port, a path and an argv are mono (§2). What a session is *called* is a name
  and is in the interface's own font, and so are the sentences about what Floti could not see.

  **A session's title is its name until a person names it.** Its panel, its
  capsule and its row in the sidebar call it by the name given by hand, else its
  agent's title (`session_title`), else its `-n` name (`sessionLabel`), and so do
  the dialogs and toasts that name it. A child keeps the name its parent gave
  it, because its parent reports on it by that name. The header truncates a title
  as it truncates any long name, with the whole of it on hover. Renaming a
  session and leaving the field as it opened writes nothing, so it keeps
  following the title; clearing the field returns it to the title.

  **What could not be read says "Unknown", never nothing.** "This session holds
  nothing" and "Floti failed to look" would look the same as an empty list, and
  only one of them means it is safe to start another agent. The ports and the
  processes each have their own unknown, because the two reads fail
  independently.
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
- **Page bars**: a page's own controls sit in one row directly under its
  header, as tall as a strip - scope switcher, what is
  being looked at, counts, the page's controls and a refresh (`PaneHeader`). **No mark and no title**: the header
  above already names the page, and a second name a row down is what made the
  header read as a card on top of somebody else's page. It **measures itself,
  not the window**: any of these may have only part of it, so a `lg:` media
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
  across the whole bar. A web page's header and its capsule
  have the site's icon, and the globe for a site with none
  or with one that does not decode. The icon is the site's own picture and the one thing in a
  header Floti does not colour.
- **Empty states** (`EmptyState`): the destination's icon in a 36px well, a
  title saying what is empty in 13px/500, one sentence in `fg-subtle` only when
  it says what to do, and the way on as one button where there is one
  (`action`): the primary button that
  fills the surface, its shortcut after the label in mono ("New session
  Ctrl+N"), or a secondary Try again where it could not look. Each surface's
  wording is the onboarding design's: "No sessions yet", "No history yet",
  "No profiles yet", "No roles yet", "No workspaces yet",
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
    start agents", "Agents per session"). Never a role or a
    program. Tool, command, flag, channel, field, folder and identifier names
    (`floti-agents`, `floti agent`, `agents:list`, `backend:`) keep their
    names: they are interfaces, not words a person reads.
- **Stat groups**: a tabular figure in `text-page` over its label in
  `text-meta`, `fg-subtle`. No card.
- **Status bar**: `text-meta` in `fg-muted` straight on the canvas, 28px tall,
  with no line over it and none in it: what belongs together stands together,
  16px from the next. On the left, which Floti this is: "Floti 1.2.0", then a
  build that is not an ordinary install (`dev`, `dev · live`, `portable`), both
  in `fg-subtle`, and a newer release (an offer in `accent-text`). The version
  leads because it is what the bar is read for when something is off. Then your
  sessions, each count with its state's mark ("2 working", "1 needs you", "1
  in error", "1 running" with the command glyph for a command child that runs
  and reports nothing, "1 waiting" on work of its own, "2 idle"), or "No sessions running", then each host
  sessions run in. On the right, each plugin's item, then the panels' key while
  it is on. What can be pressed is
  only its words, with `fill-faint` under the pointer. The bar names nothing
  that belongs to one agent: which CLI a session runs, and its version, are in
  Settings, and a missing CLI is the banner's to say. The scan time is in
  Settings too: it is a fact about Floti nobody acts on.
- **Section labels**: `text-heading` over a section of a page, `text-label` in
  `fg-muted` over a group in a list or a menu.
- **Launch disclosure**: a control that starts a process gets a sentence
  beside it naming what will run, in `text-meta` `fg-subtle` with the machine parts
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

  - **The pinned projects come first**, by name under Pinned, and every other
    under Projects by when it was last worked in, the one in front first. The
    list scrolls at 330px. Something typed makes them one list. A pinned project
    whose folder is not there keeps its place, says "folder gone" and can only be
    unpinned.
  - **A folder's conversations sit under it**, indented to its name, and only
    under the highlighted one. A section of its own at the foot of the list
    could be reached only by arrowing through every other folder, each of which
    would take the section over on the way.
  - **A click highlights; it never starts.** Enter, a double click, or the key
    foot's **Start** does, the sheet's one main button, and so does the terminal
    button on a project's row, which starts what the host starts by itself (a
    right-click on it picks the program). That is the launch-disclosure rule: the sentence for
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
    the host has two or more programs, narrowed to the role's, on a line of its
    own with Model beside it. The
    sentence says "as the research-lead role", every flag the role adds,
    that its instructions go in after the project's, and that it can start
    agents where it can; a role that works in a worktree names the
    new worktree, its branch and what it is cut from, and outside a git
    repository the refusal replaces the sentence, in `danger`, and Start is
    off. The key strip's Tab says Role.

  Its foot is the main button, with its key in it, and the other keys as buttons
  that look like hints: the key in mono, the word beside it. At the right of the
  field are Rescan, New workspace and Add folder as icon buttons, before
  it in the tab order, and the host's switch while there are several.
- **The picker** (`OpenPicker`) is the one way to open anything beside a session:
  a panel's **Open beside**, **Add panel** in a group and where nothing is open, and V and H after the panel
  key. It is the launcher's palette shape, 640px, and one field finds sessions,
  terminals, files, artifacts, web pages and projects' Files by name. Each row is
  its icon, its name with the letters that matched in `accent-text`, where it is
  in `fg-muted`, and what it is at the right.

  - Before anything is typed: **Recent**, what was in front last and is not on
    show, then **New** - Terminal, Session, Web page and Files, each with the
    folder it opens in. Session opens the launcher, whose session goes beside.
  - Typed, a name that starts with it comes first, then a word that does, then
    the letters anywhere; among equals, what was in front last. An address has a
    row of its own.
  - It opens on the side that was asked for: right for V and the button, below for
    H. What is picked is kept, and the sidebar stays as it is. Arrows and Enter
    work it, and Escape gives the keyboard back to what had it.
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
- **The restore offer** (after Floti stops without shutting down): a page over
  the panels, not a dialog. It is the first thing
  a start after a crash has to say, and somebody may want to look at the rest
  of the window before answering; closing it is "not now". One list on
  `surface-raised`, a row per session the crash took - its name, its
  folder and branch in mono, its profile, when it was last spoken to - all
  ticked. A session that cannot come back is still listed, unticked and greyed
  with the reason in place of its folder: one missing from the list would read
  as Floti having forgotten it. The disclosure is one line under the list
  (`claude --resume`, in its own folder and profile, where it was), and the
  primary button counts what it will do.

- **A file's panel** (from Files, Ctrl+P or Open beside): read-only, and
  drawn on the panel itself, with no field round it, because it is read beside
  the session changing it, and VS Code is one click away to change it. A click
  opens it in the session's reused spot, where the next file takes its place
  until it is kept (**Keep**, a double click on its row, or Ctrl+P). Its header
  has the file's name and folder, and its menu Open in VS Code, Explorer and
  Copy path.
  Under the header is the path inside the project in mono, the folders giving
  way before the name, and at the right how the file stands against the last
  commit in `fg-muted` beside a 2px `success` bar ("2 lines changed since the
  last commit", short form "2 changed" below 520px). The lines that
  differ are marked as a diff marks them: `success` at 11% behind the line, a
  2px `success` edge where the gutter meets the code and the number in
  `success`; a removal is a short `danger` tick across the line boundary. A
  26px status line at the foot: caret position, language, line endings, Wrap
  (`filesWrap`, so it holds for the next file), and "Read only". A file that is
  gone, binary or past the size ceiling is a centred notice with VS Code and
  Explorer as the way on, never an empty pane.

  **A note or an HTML artifact opens rendered.** That row ends in a small
  segmented switch - **Preview**, **Source**, and for markdown **Edit** - held
  per file. Preview is the note as a page (frontmatter as chips in a row above
  it, only when there is some) or the artifact in its sandboxed frame; Source
  is the plain file view above, git marks and all; Edit is the editor beside a
  live preview, with Save and Revert in the status line - the one place
  Floti writes a file, through the snapshotted `content:write`. Entering Edit
  keeps the panel. One with a draft not on disk says so under its name, and the
  draft outlives the panel closing: opening the file again brings it back, marked unsaved. HTML has no
  Edit: an artifact is generated, and its editor is whatever generated it.
- **Files** (`FilesPane`) is one project's tree in a panel, opened from the picker,
  a project's page, a project's row in the launcher and an agent's
  `desktop_open`; its header names the project, and its menu has Explorer and VS
  Code for the whole project. Under the header, a **Go to file** field that is a
  button: it opens Ctrl+P on this project. Rows are `h-line` - caret for a
  folder, the page icon for a file, the name - and git's short letter at the right in mono
  (`M` in `warn`, `U` and `A` in `success`, `D` and `!` in `danger`, `R` in
  `accent-text`); a folder holding a change wears a 5px `warn` dot there
  instead. Under the pointer or the keyboard, the letter's slot shows the row's
  hand-offs - VS Code, Explorer, copy the path - as 20px icon buttons. The file
  in focus has the chosen fill. Ignored folders are listed greyed and never opened;
  `.git` is not listed. A project git could not be asked about says so at the
  foot in `warn`, and one outside any repository says "Not a Git repository" -
  neither is drawn as clean.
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
- **Artifacts** are the pages agents made: all of them on a page the rail opens,
  and each in a panel of its own. Neither knows what it is drawn in: they are a pane's whole
  content and read only their own width.

  **The grid** is pictures, not rows: what a page looks like is how it is
  found again. A 7:5 tile on `fill-faint`, `rounded-field`, with no edge, then
  the title at 500 with its age at the right, then the agent's mark, its name,
  the session and, where it is not this PC, the computer. One to four columns
  by the pane's width, 20px between them and 28px between rows. Until a
  version has a picture its tile holds words: what it is, its title and its
  line. Over them are one search, the count and the order; the title is
  the page's header's. The host
  has a picture from the first desktop that shows the version; nothing is
  drawn out of sight to make one.

  **One artifact** is its page to the pane's edges, under a bar: who made the
  version and when, then `Version N`, which lists the versions in a 242px
  column at the right, then **Ask for changes**, a quiet button, and a menu
  with Delete. In a narrow pane, as beside its session, the bar starts with
  the version, a menu, and leaves out who made it. Ask for changes opens a
  field under the button with where it goes at its foot (`To CI cache`,
  `Resumes CI cache`, `Starts a session`); what was typed stays until it is
  sent. Delete asks first. A page brings its own colours: its frame is a
  foreign ground, white under a page that sets none, on the phone too.

  **Share**, in its panel's header, opens what it is shared by under the
  button, at 424px: **Tailnet** and **Public**, parted by a line, each with its
  address in mono, Open link, Copy link and Stop sharing at the right, or Share
  while it has none. While anybody can open an artifact, `Public` in `warn`
  starts the line under its name in its panel's header, and stands beside its
  title in the grid, beside its name in the strip while its panel is minimized, and in the
  sidebar on the row of the session that made it, or whose child did. In a narrow
  panel Share is its icon alone, and in the narrowest the version is its icon.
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
  as a page: turns run across the column, the user's on the
  faint fill, tool calls folded to one mono line. The match it stands at is on
  the chosen fill.

## 5b. Shell chrome

- **The frame**, left to right: the **rail**, the **sidebar** (256px), then the
  **panels**. The sidebar and each panel is a card; the rail stands on the canvas,
  as do the title strip above it all and the status bar below.
- **Title bar**: Floti draws its own 36px strip: the accent mark at 24px, the
  button that puts the sidebar away and brings it back, and what is on show.
  Anywhere without a control it drags the window.
  - A session is its project, a chevron and its name (`TitlePath`).
  - A group is its icon, which draws its panels, its name, which a double click
    renames, what it holds, its menu and Add panel (`GroupBar`).
  - A zoomed panel adds its name, a small map of the panels with it filled,
    how many others there are, and **Restore panels** (`ZoomTitle`). The
    sidebar's button is away, as the sidebar is.
  - Under a page over the panels it names nothing: the page's header does.

  Each OS puts its window controls into it its own way (`main/chrome.ts`):
  - **Windows**: the native bar is hidden and the Window Controls Overlay
    paints the min/max/close buttons at the right in the canvas's colour and
    `fg-muted`, retinted on every theme change. The strip keeps 144px clear
    at its right for them, and the mark sits centred over the rail so the two
    read as one column.
  - **macOS**: the native bar is hidden (`hiddenInset`) and the traffic
    lights sit at the left, centred in the strip (14px in, 10px down). The
    strip's first 80px are theirs - nothing interactive, no mark, no page -
    and the mark sits in its 48px column right after them. No right reserve.
  - **Linux**: the native frame stays, and the strip sits under it as on
    Windows.
- **The mark** (`FlotiMarkIcon`, `FlotiMark` on the phone): the longship in
  one colour, its eye an opening, filled with the text token of where it sits -
  `accent` in the title bar (24px) and `fg-muted` in the New workspace and
  profile dialogs' headers (16px). It comes in four cuts, and its size picks
  one (`flotiMarkAt` in `flotiMark.ts`, for both apps); no caller does:

  | drawn at | cut, in `assets/brand/` | what it has |
  |---|---|---|
  | 128px and up | `ship-full.svg` | everything |
  | 40 to 127px | `ship-mid.svg` | no oars or shields, two waves |
  | 28 to 39px | `ship-small.svg` | a solid hull, one wave |
  | under 28px | `ship-smallest.svg` | the same with a plain sail |

  Never under 16px: below it even the smallest closes up. Android's
  notifications draw the smallest (`floti_mark.xml`). A filled mark in accent
  is a glyph, not a flood: at 24px it lays about 220px² of ink, under the 256 a checked 16px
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
  artwork's colours are not tokens: no component draws in them. The lockup (the mark
  and the word, `lockup-ship.svg` and `lockup-ship-dark.svg`) heads the README
  and is not used in the app's chrome.
- **The rail**: 48px of 36px icon buttons, `rounded-field`, each
  a 20px glyph (`RAIL_ICON`) drawn with a stroke thinned to keep the 1.6px line
  of the rest of the chrome - bigger, not bolder. It holds what is not a panel:
  Sessions, Profiles, Roles and Artifacts, the plugins after a space, and
  Settings pinned to the foot. Files, a web page and
  a terminal open from a panel's Open beside and a group's Add panel. The order is fixed: a rail that reordered itself
  would move under muscle memory.

  **A right-click lists every destination with a tick** (a `Menu`), as VS
  Code's activity bar does; unticking one takes it off the rail
  (`railHidden`), and a group left empty takes its space with it. Settings
  is listed ticked and disabled: it is where the rest come back from, and the
  setting's validator refuses it outright. Hiding is not disabling - Ctrl+P,
  Ctrl+N and every other way in still work.

  An item is one of two kinds and says "here" differently. A **view** swaps
  what the sidebar shows - Sessions, Profiles, Roles - and is current
  with the chosen fill; pressed again, it puts the sidebar away. A **page** is
  drawn over the panels - Artifacts, Settings, a plugin's - and is current, with
  `fill-faint`, while it is in front; pressed again, it closes and the panels
  are back as they were.

  **Showing a session leaves the sidebar alone**, on whichever view it is. A
  put-away sidebar stays put away: only a rail icon or the sidebar's own controls
  open it, and only the user closes it.

  **Settings is one page** (`SettingsFrame`), and the sidebar beside it stays as
  it is. Its pages are a list at its left, sidebar rows with their icons in three groups, each
  under its label, and beside them is the one picked; under 640px it shows one
  or the other, with **Sections** leading back to the list.
  **Preferences** is this computer's window: Appearance, Keyboard, Speech dictation,
  Terminal, Browser & files. **Work** is what each computer keeps and enforces for every
  session on it: Sessions, Agents, Programs, Workspace, Plugins. **System** is
  Computers & phones and Updates. What belongs to one of them is an inner page: Session
  archive in Sessions, Session permissions in Agents, Pi settings and Local models in Programs, Secrets and each plugin in
  Plugins, Web sharing in Computers & phones. An inner page has the way back to its parent over its title,
  and its parent is the lit row.

  A page has its title in `text-page`, then its groups, each with a
  `text-heading` and set apart by an `.island-rule`; a page that is one group has
  no heading of its own. A setting is a row, 38 at least (34 in a run of numbers), with its
  label and hint at the left and its control at the right, with no box and no
  line between rows. One that is on or off is a `Switch`. A page whose values a
  computer keeps has the host switch beside its title, while there is more than one
  computer, and its pick holds from page to page; changes save on that computer as they are made.
  One that cannot be reached shows its values as Unknown (`fg-subtle`, in their controls'
  places) under one notice on `fill-faint` with a `danger` warning glyph and a link to
  Computers & phones - never defaults.

  **Its search** is in its header (6px taller than a strip), in line with the page, 30 high and at most 342 wide, with
  its shortcut or the count at its end; a panel has it over its pages. While something is
  typed the page is **Search results**: each setting that matches, under the name of its page, which opens
  it. A result is the row its page has, with its real control and its icon before it, what was typed underlined at
  500 weight, and `chosen` under the one the arrow keys are on. Speech dictation is always this PC's, so its results say
  This PC beside their names while another computer is picked. What is too large for a row
  is its name and what it stands at, and opens its place. In the list, pages with results say how many and the rest
  are `text-off`. Going to a result opens its page with that row focused, on `chosen`.

  **Local models** is the picked computer's. Until llama.cpp is there it starts with the download:
  how far it is with Stop, or why it failed with Try again as the main button, and where it goes; a
  computer with no download says so. Locate, quiet, stands beside the download's button, and alone
  where there is no download: it picks a folder on this computer, and elsewhere opens a field for a
  typed path. Why a place was refused is said under the row. Then the models found, each with its size and
  whether it fits, the folders and the **Servers**: each with its name, its address in mono, unless that is
  its name, and how many models it has, or "Doesn’t answer" or "Wants a key". One the user added has
  Remove. Add server opens a field for an address. With none there is only the heading. With llama.cpp there the card and the memory stand first, each
  with Change, then llama.cpp: a downloaded one has Locate and Remove, a located one its folder and
  Stop using. Then the Preset file: Choose, or its path in mono, cut, with Stop using, and why it is
  not used in `warn` under the name. One the computer's environment names has its path and Choose. Each model has Options, the loaded one Unload too. A model's options take the
  page's place: what is not set reads as the preset file has it, else Automatic. Until the host's first look is done the page says
  only that it is looking. A host that says nothing of local models has no page and no row for it.

  **The host switch** (`HostSwitch`) is the one control every surface that
  shows one host at a time uses: History, Files, Roles and Settings.
  In Settings it has no ground of its own (`form="flat"`): a computer's icon, then the names. It is a segmented control while it has at most three hosts and
  they fit where it stands - measured, not counted, so one window changes form
  as its sidebar narrows. Otherwise it is a button on `fill-faint` naming
  the shown host (mono for a host on another computer, cut with an ellipsis),
  with its state's ring (`success` while connected, `danger` while
  out of reach) and a caret, which opens a `Menu` of every host the window is
  connected to or trying to reach, in Settings › Computers & phones' order with This PC
  first: each with its ring and its state on the right (`danger` for out of
  reach), the shown one ticked. A host out of reach can be picked; its surface
  says why it cannot be read.
  The rail sits outside the sidebar's `aside` on purpose: it is a column of
  titled buttons, and inside the `aside` every "first project row" selector
  would land on it.
- **Start-up** (`StartupSteps`): from the window's first frame until its
  layout arrives, the panels' place holds one island,
  saying what Floti is doing: the label "Starting Floti" over the steps of
  main's connect to this PC's host (`hostLink:step`). Installing the host and
  connecting are always listed; starting it, or updating it to `<version>`,
  once it is the step. A step done takes a `success` check, the
  one under way a web page's spinner (still under reduced motion) and `fg`
  text, a step to come a faint ring in `fg-subtle`. A step that has run 4 s
  says what it waits on and the seconds so far in mono ("Waiting for this
  PC’s host to start · 6 s"), so a slow start reads as slow, not hung. `ready`
  keeps the view up until the layout is there, so the window goes from the
  steps to its panels with no empty window between. A host that refused this
  Floti or cannot be reached is the host notice's to say; the steps step
  aside for it, through main's retries too. Where there are then no panels to
  draw, the island says only "Waiting for this PC’s host…"
  (`StartupWaiting`), never the
  welcome page, which would offer folders the host cannot read. This PC's
  line in the sidebar says connecting meanwhile, with "Installing the host…" or
  "Starting the host…" under it, and waiting while the host cannot be used.
- **Panels** (`PanelArea`): the window shows one session at a time, as its
  **arrangement**: the session, and what it or the user opened beside it, each a
  panel under its header, split side by side, one above the other, and either
  inside the other. Pressing another session in the sidebar brings its own
  arrangement, as it was left. A session that already has a panel on show takes
  the keyboard there and is never drawn twice. A panel is not split below 200 by
  140px.

  **What opens stands beside the session that made it.** What is read one after
  another - a file, a web page, an artifact, a plugin's page, a project or
  settings an agent opened - goes in that
  session's one reused spot, in place of what was there, until it is kept or
  moved. A session, a command and a terminal have a panel each. The first panel
  takes half of the session's side, and the next ones stack below it, taking no
  room from a panel a person placed. One that closes gives its room back to its
  stack, each in proportion. What an agent opens never takes the
  keyboard, nor the panel the user is in, and changes nothing on show while its
  session is not. History, which takes the keyboard, is offered in a notice
  (`HistoryToast`) with **Show**.

  **Closing a panel ends nothing.** A session runs on and keeps its row in the
  sidebar; ending it is **End session**, last in its header's menu. One that
  ends by itself keeps its row until it is closed. Closing the
  last panel shows the session used before.

  **What belongs to no session is a page over the panels**: a project, Settings, Artifacts, a role, a past conversation, the restore offer,
  opened by the user's own click. Its
  cross, or a press on a session, goes back to the panels.

  **A panel is moved by dragging its header**, or with the arrow keys on its
  grip. Over another panel the drag takes the half at the nearest edge, on
  `surface-raised` with a 2px `accent` line toward what stays, and the words
  for it ("Move to the left"), sliding between edges in 100ms. An edge too
  close to share shows nothing. A web page is a native view over all of this,
  so it is off the screen for the length of the drag, with a still of itself in
  its place. **Zoom** has one panel fill the window beside the rail, the
  sidebar's part too. Again, Restore panels in the title bar or Escape after the
  panels' key gives the others their place back, and so does asking the rail for
  a view.

  **A minimized panel waits in the strip** (`PanelStrip`), a card 32px high under
  the panels with the space between two of them over it, there only while something is in it.
  **Minimize** in a panel's header, M after the panels' key, or its header
  dragged onto the strip puts it there; what it shows runs on, the others grow
  into its place, and the keyboard goes to the panel used before it. **Minimize
  others** in its menu, or Shift and M, puts all the others there. The last panel
  standing cannot be minimized. What there is no room for is minimized by Floti.
  Each in the strip is 24px, its icon at 14px and its name in `text-body` at 500,
  `fg-muted` and with no fill, on `fill` and in `fg` under the pointer; a session has
  its state's mark after its name, and one that needs the user says so in `fg`.
  A panel with tabs is one, named by the tab in front. The latest is last. What
  does not fit is in a menu at the right, "3 more", but one that needs the user
  is always in the strip. Pressing one puts it back where it was, with the share
  it had and the keyboard; where nothing it stood with is there, it opens as
  anything else does. Pressing its session's row in the sidebar does the same.
  Dragged out, it stands where it is let go. A right-click opens
  its panel's menu, with Restore first and Close panel last.

  **A panel can have a window of its own**: **Float** in its header, F after the
  panels' key, or its header dragged out of the window. Its place closes up. The
  window is the panel's header and its card on the canvas, with the system's
  window buttons, and the panel's name for its title. **Return** in the header,
  F or X after the panels' key, or closing the window puts the panel back; Z
  maximizes it and an arrow goes to Floti's window. The sidebar and the capsules
  show it as before, and a click there brings its window forward. Where nothing
  else is left to show, its place says "In its own window", with **Show** and
  **Return**.

  **Every panel is reached from the keyboard** by one key, Ctrl+Space (on a Mac
  Ctrl+Shift+Space) unless
  Settings has another (**Panel key**, Keyboard), and the key after it: an arrow
  goes to the panel on that side, Shift and an arrow moves the panel, Alt and
  an arrow sizes it, V and H split it (the **Open beside** picker, for what
  goes at the right or below), M minimizes it and Shift and M all the others, Z zooms it, F gives it its own window, X closes it and Escape restores the panels
  while one is zoomed, and else only leaves. S opens the switcher, below. It works
  whatever has the keyboard; with no panel on show, or under a page such as
  Settings, only S does. Moving and sizing stay on for the next arrow;
  anything else ends it, and a key that means nothing types nothing. Pressed
  twice, the key goes to the program. The status bar names the key at its right,
  after a keyboard icon, in `fg` while it is on and `fg-muted` otherwise; when half a second passes with no next key,
  the keys are listed (`PanelKeyList`) in the window's bottom right corner, above the strip and over
  a web page too, with the panel they act on. The list takes neither the
  keyboard nor a press's place.

  **The switcher** (`Switcher`), S after that key, goes to any group, or any
  running session in none, on every connected computer; a session's name finds
  the groups it is in. It is a palette at
  980px: the field "Find group or session" over tiles, four to a row and fewer
  in a narrow window. A tile is a small plan of the panels, 136px high, each
  where it stands, on `fill` (a terminal on `surface-sunken`), with its
  state or icon and its name at 11px; a strip of tabs is one, named by the tab
  in front. Under it are the state mark, the name at 500, how long ago it was
  used, or "Here" on the one on show, and what is in it. What needs the user
  comes first, then what was used last, and the one used before this is chosen,
  so S and Enter go back and forth between two. Letters filter by name; one
  found by a panel in it has that panel on the chosen fill, and Enter goes to
  that panel. The four arrows move, Enter or a click goes, and Escape or a
  press outside leaves everything as it was.

  **Ctrl+Shift+Down and Ctrl+Shift+Up go to the next session and the one
  before** (**Next session**, **Previous session**, General), with no list: the
  same groups and the sessions in none, in the sidebar's order from top to
  bottom, and round. Held down, they go on.

  Every divider is the gap between two panels, empty at rest, with a short grip
  in the accent under the pointer and a 9px target. Where the panels are joined it
  is the line between them, 1px of its own that nothing painted over a panel
  covers, and it goes accent. Dragging one moves only the two panels either
  side of it, neither below its minimum; double-clicking shares its split
  evenly. The shares are part of the saved arrangement, written once when the
  drag ends.

  **What a session started stands under its terminal as capsules**
  (`Capsules`), in at most 45% of the panel's height, over a line in `border`
  and at most 760px wide. They are one line until the user unfolds
  them, and stay as the user left them for that session. The line counts them
  ("4 child sessions, 2 commands"), says how many are open, work and need the
  user, and names the open ones at its right. One that needs the user stands
  under it with its answers though the rest is folded. Unfolded there is a row
  each, the one that needs the user first: the program's mark (a command has
  `CommandChildIcon` in its state's tone, `commandTone`, and its name in mono),
  the name, what it does in a pill on `fill-faint`, or "Needs you", "Failed" and
  the like at 500 with no pill, and at the right for how long, or "Open". The
  ones that finished are one row, "3 finished", which unfolds. A command that
  failed keeps its capsule until it was opened, or the session starts a later
  command. A web page the session still drives that has no panel has a row
  after them, with its icon, title and site. Capsules never take room beside the session, so starting a child
  never resizes its terminal by a column. Pressing one opens the child's panel,
  or goes to it.

  **A child asking for permission is answered in its capsule**, which stands on
  `fill-faint` with what it asks to do, **Allow once** and **Deny**, only while
  the host says it waits on that prompt and can answer it. The first one's Allow
  once is the main button.

  **A child's report is a note over its terminal**, from the child's
  `agents_report` until its next turn starts: "Reported done", "Reported
  stuck" or "Note" at 500 and the start of the report on one line, in
  `text-secondary` on `fill-faint`, at least 30px high. It is one button: a
  press shows all of it, wrapped, and another folds it back. A command and a
  child that ended have none. Its focus ring is drawn whole over the header and
  the terminal beside it: a panel clips with `overflow-clip` and
  `overflow-clip-margin: 4px` (`FOCUS_RING_ROOM`).

  **How a session ended** is said in a bar at its panel's foot: "Stopped" for
  one the host ended, in the ended tone and never `danger`, because the number
  a system gives a process it killed is not an exit code, and "Session exited
  with code <code>" in `danger` for one that exited by itself with any code but
  0. An exit code is the number the OS reports wrapped to a signed 32-bit value
  (a crash such as 0xC0000005 reads -1073741819), everywhere the window says it.
  A command that ended before its screen was carried here shows the last lines
  it printed.

  **A child that needs a person says so in the sidebar too**: its parent's row
  is among those that need the user, with the child's name and what it asks under
  it.

  **Ending a parent asks in the window's one question for ending a
  session**, and lists the children that end with it: a 26px row each on
  `surface-raised`, `rounded-raised`, 12.5px `fg`, with the child's dot or
  terminal glyph, its name, and at the end in 12px mono `fg-subtle` its agent
  and branch as `Facts` ("command" and the command line for a command, cut by an
  ellipsis where it is longer than the room and whole in the row's title). The sentence above the list reads
  "Ending it stops the Claude Code session in <folder>. It also ends the 3
  sessions it started:". A child started to outlive its parent is not
  listed: one 12px `fg-muted` sentence under the list says it keeps running.
  The button counts
  what ends, parent included ("End 4 sessions", "End session" when nothing
  else ends), and Cancel has the focus. A host's own question, asked of this
  window for a session another client ends, is drawn the same and names the host
  as the window's questions do ("this PC’s host" for the local one); the frame's
  "on This PC" is this document's wording of that name, not a second one.

  **A child that needs a person has a toast, and a window that connects to a
  host has While you were away, which lists the standing notices this device
  has not shown before.** A notice this device was given once, before a
  dropped connection or a restart, is not listed again; it stays in the
  notices until it is dismissed or its cause goes. Both are drawn as every
  `popup` is, the toast 330px wide and the list 372px (each no wider than the room left of the panels, less the 8px inset and the 4px gutter, so a narrow sidebar
  makes them narrower and not cut off), drawn in one stack at the window's left edge, 8px in and
  just above the status bar, over the rail and the sidebar. That is where no
  browser view reaches, so they are not overlays and do not stand the page down;
  with the sidebar hidden the stack is over the panels and does stand it down.
  The stack is not drawn while a question is up, and comes back when
  it closes.
  The toast has the waiting mark, "worker-2 needs you" in `text-strong`, a
  close button at the end, a `fg-muted` 12px sentence (what it waits on and
  who started it), and Show, its main button. A child on screen as a
  panel or a capsule gets no toast: that says it. While you were away on the
  host's name has its close button in the header and a row for
  each notice: the waiting mark (the error's cross for an error), what it is about in `fg` (for an error, what happened: "worker-2 ended in error", "worker-2
  couldn’t start" or "worker-2 reported an error"), the sentence in `fg-muted`, and Show for a child that
  needs you or Dismiss for a refused start or an error. Its close button closes
  it in this window only. The frames draw the stack at the right edge; here it is
  at the left so that it cannot sit under a browser view. Each away row reads
  "Waiting on a permission prompt since 03:12. Started by api-refactor."

  **A refused start leaves a one-line notice under the parent's row in the
  sidebar.** It lines up with the row's name on `fill-faint` at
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
- **A project page's Terminal** opens a plain shell in the project's folder as a
  terminal panel. The page carries no terminal of its own, so closing it ends
  nothing.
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
  | panel dividers | pointer capture, `pointermove` on `window`; over a web page main passes the mouse on | yes - `buttons === 0` ends the drag, and writes where it ended |
  | a panel moved by its header | HTML5 `dragstart`/`drop` | n/a - the platform owns the gesture; the drag ends at the window's `drop`, because the header's own `dragend` is lost when it is drawn anew where it went |
  | profile list reorder | HTML5 `dragstart`/`drop` | n/a |
  | terminal text selection | xterm's own handlers | n/a - not Floti's code |

  Capture also fixes the case a `buttons` check only mitigates, which is a
  release *outside the window* that delivers no `mouseup` at all. A new handle
  takes capture. The HTML5 rows are a different event family that
  `sendInputEvent` cannot produce at all, which is worth knowing before writing
  a check for one.

  A driver drives these with **`drag()`** (`main/bridge.ts`), which holds the
  button, and counts what was delivered with `tracePointer` - so "the app
  ignored it" and "it never arrived" stop being the same red line. `SESS-15`
  and `S-21` both assert `buttons: 1` for exactly that reason.
- **Sidebar**: 256px, showing the view the rail chose. A header as tall as
  a pane's (`h-strip`) names it in `text-heading` and carries its few actions as 28px icon
  buttons; the view fills the rest. The views:

  **Sessions** is the groups with their sessions, then the sessions in no
  group, under one filter field ("Find group or session"); a session's name
  finds its group, with that session under it. The header's action is New session.

  **Groups** is always there, with its +, which takes a name in place; with no
  group one quiet row says "Drag a session beside another". A **group** is one
  line: an icon that draws its panels as they stand and its name, and at the
  right "3 panels", "2 ended" or "empty" where it has no session. Pressing it
  shows it as it was left. Its sessions are rows under it, 22px further in,
  without their project and the sign of what is open beside them, those that need
  the user first; pressing one shows the group with the keyboard in that session,
  brought back if it was minimized. A session in two groups is under both, and
  what it asks under the first. The group on show stands on `fill-faint` with its
  sessions, its name at 500, and the session in focus has the chosen fill. A
  row dragged from a group to Sessions, or its menu's **Take out of group**,
  takes the session out. A session's row dragged onto a group's name or its rows
  puts it in that group, out of the one it is dragged from: all of the group
  takes the drop's look with "Add to" and its name, and one that cannot take
  it, as it has the session or is another computer's, shows no target. What is
  on show stays so.

  **Two sessions are together only in a group.** Putting one beside another
  makes it at once, by whatever way: what the session has open comes along
  minimized, and the group is called what its sessions are ("Customer import,
  Return labels"), with that name selected in the title bar, so that typing
  names it and Escape or going on leaves it.

  A **session** is one line, `h-line` high: its state's mark, the program's,
  whose name is its tooltip, its name in `text-body`, its project in `fg-subtle`,
  and one short word at the right in `text-meta`: how long it has been working
  ("4m"), "waiting 10m", "idle", "ended". A row says nothing twice: the project
  is left out where it is the name.

  **Needs you** is the waiting mark and those words in `fg`, medium, the same in
  a session's row, a capsule and the status bar (`NeedsYou`); a
  session's row has the mark at its left already. The rows that need the user
  come first. What a session asks stands under its row, and what a child or a
  terminal of it asks under a ↳ and the child's name, with the answers it takes
  (Allow once, Deny), only while the host says it waits; they are plain, as the
  main button in view is the panel's.

  **What is open beside a session** is one sign at the end of its row: a window
  with its right part filled and how many panels its own arrangement has but the
  session, docked, in windows of their own or minimized, in `text-meta` and
  `fg-subtle`, `fg` under the pointer. With none there is no sign, and what a
  group's arrangement has is not counted. Resting on it, or on the row with the
  keyboard, brings a card past the sidebar's edge, "Beside" and the session's
  name over the panels' icons and names: a `popup` of a menu's rows, which a web
  page stands down for. The right arrow goes into it, the left one and Escape
  back. Pressing a row goes to the session with that panel in front.

  A session's row stays one line at every width. Its project goes first, whole
  once it has less than 40px; then the name is cut; and where 56px of that would
  not stay, the word goes too. The sign and "Needs you" always stay.

  A **terminal** has a row while it is no session's, numbered where several share
  a name ("app 1", "app 2"); a session's is among its panels. A file, a web page
  or an artifact open with no session has a row too, after them.

  Every row has a right-click menu: Open, Open beside, and what its panel's or
  its group's menu does. Rename takes the name in the row.

  A row names its computer only while
  several are connected, and says `Public` in `warn` before the word at its right
  while an artifact of its session is public. Where the sessions outside Floti could not be
  read, a line under the list says **Outside Floti**, Unknown and Try again.
  A session started outside Floti is dimmed and opens its
  Details. A session's children are in its panel and have no row; one whose
  parent has ended has, with "from" and the parent's name. One that has ended
  keeps its row until it is closed, with a Close button where its word is, under
  the pointer. The session in focus
  has the chosen fill, the others on show `fill-faint`.

  A session's, a terminal's or another panel's row can be **dragged beside a panel**, which shows where it would stand. One
  that cannot stand there, as a session of another computer in a group, shows no
  target.

  **Profiles** is the profile list, with Import and New in the header. It is
  only mounted while it is the view. A profile is a row of two lines, its name
  and what it adds, with its workspace at the right in `fg-subtle`; under the
  pointer its actions take that place. **Roles** is the same rows, with what
  could not be loaded and what ships with Floti under labels of their own.

  **A computer has a line only while there is something to say of it**: it is not
  live, or its floti is not this desktop's. The line is a 9px ring, its name in
  mono and one `text-meta` word, and under it, while it is not live, one plain line that
  says the same, all of it in 12px `fg-subtle`, centred (the line its link last
  wrote in mono 10.5px). The rows of its sessions stay in the list, dimmed. With
  another computer added the list ends with Add computer; before that it is in the
  list's right-click menu. The phases:

  | phase | dot | word | line under it | rows |
  |---|---|---|---|---|
  | connecting: nothing heard yet, or retrying before it was ever live | `fg-subtle` ring | "connecting", `fg-subtle` | "Connecting to build-box…", and why it waits where there is more to say | dimmed |
  | loading: connected, its sessions not listed yet | `success` ring | "loading", `fg-subtle` | "Loading sessions…" | as read |
  | unknown: connected, and listing its sessions failed | `success` ring | "unknown", `warn` | the empty-state pattern's Unknown: "Floti could not list the sessions on build-box." and why, with Try again, which lists them again | as read |
  | live | none | none | none | as read |
  | reconnecting: the connection dropped after it was live, and Floti is trying again | `warn` ring | "reconnecting", `warn` | "Reconnecting to build-box…"; once a retry has failed, the reason as every surface words it (`classifyHostFailure`), the line its link last wrote, and Try again, which reconnects now | the last ones, dimmed |
  | unreachable: never live in this run and its link fails, or stopped by what only the user can fix (its key changed, its floti refused this one) | `danger` ring | "unreachable", `danger` | the reason; where its link failed or its host is not installed, the line its link last wrote and Try again; where only the user can fix it, the reason alone, and Settings > Computers & phones says what to do | the last ones, dimmed |

  A host that was live never turns unreachable because its retries fail: a
  laptop that wakes before its network is up says reconnecting, and why, for
  as long as Floti is still trying. Try again is offered only where it can
  help. A floti that is not this one's (too old, newer or older) says so in the
  word's place.

  **This PC says it has nothing only once it has listed its sessions.** "No
  sessions yet" draws only in the live phase; before it, its line is all there
  is: "connecting", with why it waits while floti is prepared or its host
  started, then "Loading sessions…", or Unknown. A listing that fails never says
  loading for ever.

- **A group's bar** stands in the title bar: its icon and what it holds, as in
  its row, its name, Add panel, and a menu with Rename, its ended
  sessions to resume, and Remove group. Removing a group ends nothing and asks
  nothing. A group with no panels lists its ended sessions, each with Resume, and
  has Add panel. The cross of a session's panel in a group takes the session out
  of it, with what was opened for it. With one session left, a group that still
  has the name Floti gave it goes, and that session has what stood there; one
  the user named stays.
- **Open before** is the tabs an earlier version left with no session, as a group
  on this device alone, with only Open and Remove group. Once it is opened it is
  a group no more: what is in it are ordinary rows and panels.

## 5c. Plugin surfaces

A plugin draws inside places Floti already has and never brings chrome of its
own. **Floti draws the frame, the plugin draws the page**: the rail icon, the
panel's header, the status bar item, the palette row and every error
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
- **A plugin's page** is a panel like any other: the plugin's icon and the title
  the page sets in its header, and the page under it edge to edge. The pages of a
  plugin with `pageStrip` are tabs of one panel of their own.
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
  `danger`, "Off" neutral. Each opens a page of its own: what went wrong first as a verdict (an unsupported `apiVersion` is
  said by name there), then its settings form drawn from the manifest's
  schema with Settings' own rows, the secrets it uses, the hosts it may reach
  and the programs and service it runs - all three in mono, because the user
  is being told exactly what this plugin can do - the tools it offers
  sessions, each name in mono with its description, under one "Allow sessions to use these tools" switch, memory and CPU, its log
  (Floti's own notes in `fg-subtle`, the plugin's lines in `fg`), and turn off,
  reload and remove. **Settings > Plugins > Secrets** lists every secret by key, with its
  hosts and plugins, and never its value.
- **The secret dialog** is a modal (`Overlay`): the key glyph, "*Plugin* needs
  *key*", a password field, the hosts the value may go to and the plugins that
  may use it, with the asking plugin and its hosts ticked, then Save. It is the
  only way a value gets in, and the value never comes back out to any page.

**The primitives.** Every plugin page gets `/__floti/floti.css`, linked before
its own styles. The theme arrives as CSS variables on `<html>` - the
roles but `message` as `--floti-<role>` (`--floti-surface`, `--floti-fg-muted`,
`--floti-accent-soft`, ..., and the palette as `--floti-hue-blue` to
`--floti-hue-violet`), `--floti-radius`, `data-density` and `data-theme`
for light and dark - and is rewritten in place when the theme changes, so a
page never reloads for it. The page stands on `--floti-ground`: `bg` on a
computer, where it is in a card, and `surface` on a phone, where it is a sheet.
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

The phone app (`packages/mobile`) draws with the same twenty-eight roles, quieter:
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
  | `plain` | 8.5% `fg` | an ordinary button; a press on what has no fill |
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
  Its four tabs are equal, 48 high and 6 inside it. The current one has the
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
  rounds of 26 with a ring around the chosen one, and under Your chat messages the same
  with Grey. A choice shows at once, in an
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
  wide table and a code block do. A terminal and an artifact keep the finger only
  where what is under it goes further that way, so a swipe from that side of the
  text, or on one that fits, turns the page and sends a terminal's program nothing.
  An artifact a few pixels wider than the screen counts as one that fits, and what a
  page drags itself, as a slider or a chart, is the page's. The screen's edges are
  left to the system's back, which leaves the session. The page on show and one
  at each side are there, and no more. Header, strip and message box keep their
  place while the pages move under them, the box dimmed until one rests, and one
  hairline stands between two pages.
- **The strip** is one line of 46 on the top edge of the sheet at a page's foot,
  over the keys in a terminal and over the message box in a chat. It is there while
  there is more than one page, the session's own agent runs something in the
  background, files were changed, or it is about a plugin's pages. Folded it says which page of how many is on show, who works, and who
  needs the user or has an error. A tap unfolds it over the keys, up to 55% of the
  screen, into a line of 44 for each page: mark, name, state or kind, since when,
  a child's line one step in. The one on show stands on the plain fill with
  Viewing in the chevron's place; any other opens its page. A command that a
  session's row could show whole is answered there with Allow once and Deny, and
  anything else in its session. Two or more child sessions that are idle and not on
  show fold into one line. The plugins' pages it is about that work on a phone come
  after its sessions, the first 5 and then a line that shows the rest; one opens over the
  session, and held it has Remove from this list. What the agent runs itself comes last, with the terminal
  glyph or the agent's mark, and opens nothing, and then the number of changed
  files, which opens their list. While the host is away it is at half
  strength and says no state. The terminal slides up under the unfolded lines, and no
  program is resized for them. Back folds it. On an ended session's page it is
  over how the session ended.
- **An artifact's page** has its name over who made it, then a row with its version,
  which opens the others, Share as a glyph and Ask for changes as a quiet button.
  It is the same one wherever it is opened: from the Artifacts tab it is among its
  session's pages while that session runs, and by itself, with no strip, once it
  does not.
- **A file's page** has its name over whose it is, then its path in mono `fg-muted`
  and its text in mono with the lines' numbers, long lines wrapped; Markdown is set
  as an answer is, and a folder lists what is in it. A path in the chat, in a message,
  a call's line or a diff, is underlined and opens it: among the session's pages
  where it is one, and otherwise by itself, with no strip. A shared web page's has its
  link and Open. The foot of both is the strip alone.
- **Changed files** is a page of its own, from the strip's line: a row for each
  file as in the desktop's side (§5e), its name in mono over its folder and the
  child session that changed it, with the lines added and removed at the end. One
  opens on its changes, with Changes and File in the header while the file is there.
  Sessions that could not be read are counted as in the side, in place of
  "No changed files" too.
- **Groups** come first in the list, while there is one or one can be made, with
  their count and a plus. A group's row has the group glyph, its name with
  what in it has ended under that, Needs you at the right when a session of it does, and a
  chevron. Its sessions stand under it, further in, each opening the group on
  itself; the sessions in no group are in their computer's section below. The
  plus opens a sheet with a name and the running sessions to pick. A held row opens
  its menu, with Add sessions, which picks as the plus does from those not in it
  yet, Rename, and Remove group, which asks nothing first as it ends no
  session. The search finds groups too.
- **An open group** is the pages of each of its sessions, one session after another,
  then those of the group's own. A session's header has the group's name before its
  program. In the strip a hairline stands between two sessions' lines, and a line
  goes down from a session's mark along those under it. A session's menu has the
  group's in a line of its own, and Add to group, which lists the groups, those it is
  in marked Added, and New group. A child session or a command has none, as it comes
  with the one that started it.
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
  their own. The child sessions it started are such a line, "Started child session"
  and its name, which goes to that session's page. "Started 3 child sessions" opens
  onto a line for each. One that is gone goes nowhere and has no chevron.
- **The message box** is one field on a sheet at the foot of the chat, over the
  keyboard: 52 high, corner 16, with Send in it at the right, 40 and corner 10.
  Empty, it names its session in one line, and it sends only while that page is on show. `/`
  for commands and skills stands in it at the left as a plain glyph. The text grows
  upward while the glyphs stay on its last line. What stands over the box, from the
  agent's question to the pictures that go along, is on the same sheet with no box
  of its own. Send has the main fill once there is something to send, and the plain
  one while the agent asks, as the answer is then the one main action. A text shows
  at once as the user's bubble with where it stands under it: Queued with Cancel,
  and with Send now before it where the agent can have it during its turn,
  then Sent, until the conversation has it. One that may not have been sent says
  so, and only the user sends it again. While the agent asks, a line over the box
  says what and opens the terminal, or a prompt's card is there. While it works,
  Stop stands at Send's left, its glyph in danger. Send never moves. `/` is there
  only while the box is empty, as a command starts a message. It lists what the
  session takes over the box, in the order its host gives, each name in mono with
  one line of description. A command that opens a screen shows the terminal once it
  is sent.
- **The message box's microphone** stands before Send, 40 and corner 10, where the
  computer can listen. It is held, or pressed once to start and once to stop, and
  has the main fill while it listens, as Send has none then. The wave takes the
  row, from the cross that throws away what was said to the time, and a draft
  stands in a row of its own over it. After that the bars rest and the microphone
  turns until the words come in at the cursor, with the keyboard as it was. Where
  Speech dictation is off, a press opens a sheet with its size and the computer it
  runs on, and while it downloads a ring round the microphone shows how far it
  is. What went wrong is a line in danger over the box. A text that was cleaned up has dots
  under the words that differ, until the box is edited or sent. They are part of
  the field's own text: they scroll with it and are cut off where it is.
- **Pictures that go with a message** come from a glyph beside `/`, there
  only where the session takes them, whose sheet has Photos, Paste while the
  clipboard has a picture, and Camera. They stand over the box as 72 tiles, each
  with a 24 round to take it out, and go with the text or without. On their way
  they stand in the message's bubble, over Sending and Cancel. One that was not
  sent puts them and the text back in the box, under a line in danger that says
  why, or stays in the chat under that line where the session has ended.
- **Pictures in the chat** stand under what they came with, whether that is open
  or not, and what the user sends in its bubble, over the words or alone, on its way too: thumbnails 132 high in the picture's own shape, 56 to 240 wide, in a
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
  foot of the screen, its top corners 22. The header says the plugin and the host and has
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
  Reply and When I’m needed, which has the session tell no more than that.
  A crash is one that needs the user: "Crashed with exit code 3".
  Needs you has Allow and Deny where the prompt takes those answers, and Open
  terminal where it does not. A text that was cut ends in "…", and one that asks
  then says "Too long to show in full." and has no Allow. The user's answer goes
  in it as theirs, and below it Floti says "Sending", "Sent", "Allowed", "Denied",
  "Changed" or "Not sent." and why. A session has one at most, and beside it one
  for what its agent wrote to the user itself, whole, with Reply, which stays
  until the session is opened or the agent writes again. A computer's are one
  group; its name is beside the agent's where the phone has more than one.
- **How much of a session is told** is Every response, When I’m needed or
  Off, chosen in the session's menu, which says what it is now and marks the default. Each computer's default is a row under the
  switch in Settings, and opens a sheet with the levels, a line on sessions that
  another session started, and Notify my phone while I use a computer. A host
  without levels has none of it.
- **Motion** is 180 ms in place and 320 ms for a page or a sheet, on one curve
  (.2, .8, .2, 1), in transform and opacity only, and none for a user who
  asked the phone for less.

## 5e. A session's chat

The desktop's chat (`packages/ui/src/components/chat`) shows what the phone's
does (§5d), in the desktop's own sizes. It is drawn from the agent's records.

- **The switch** in a session's header names the other view, Chat or Terminal. A
  session keeps the view last chosen for it, and a new one opens in the view
  chosen in Settings. A command and a terminal have no chat, and so no switch.
- **Its width** is its panel's, never the window's. From 980 on (`useWide`) the
  session's side stands at the chat's right, 29% of it, from 320 to 456 wide, on
  `canvas`, and scrolls by itself. A narrower chat has the side as one line over
  the message box, "1 of 3 done", "4 files", "1 artifact", "Dev server", "3 child
  sessions", with a state's mark where something failed, works or needs the user;
  pressing an item opens its list over the line, and pressing it again closes it.
  **Hide side**, in the session's header before the switch, does the same to a wide
  chat, and is Show side then; each device keeps that choice. It is there only
  while the chat is on show, wide enough and has something for a side: a session
  with nothing for one has the whole width.
- **The side** has, in this order, each only while it holds something:
  1. **Needs you**: the session's own request, then each child's, with its
     answers. Where there is no side it stands in full over the message box, so a
     request is always whole and is never in a chat twice.
  2. **To-do**: the agent's list, with the current step marked.
  3. **Changed files**: what the session and every session below it changed,
     running or ended, the latest first, with the lines added and removed. A file
     is there once, by its path from the project on, or from `~` on elsewhere,
     also where it was changed in a worktree. The child session that changed it
     last is named after it in `text-meta` and `fg-muted`. Pressing one opens it on
     its changes (below), a deleted one too. The count is there once every
     session's files are known. Sessions whose records could not be read are
     counted in one line under the files, or in place of them ("2 sessions
     couldn’t be read"). A host before protocol 4.43 lists what the
     session's own edits changed, and opens the file itself.
  4. **Artifacts and pages**, a line each: the artifacts, the plugins' pages the
     session is about, then the web pages it drives. A plugin's page has its
     plugin's icon, its title, and a note in `fg-muted` ("In progress"), and after them the
     child session it was linked in, where that is not this one. It is there once, the
     latest linked first, for the session and every session below it. After the
     first 12 one row shows the rest. Its menu has Remove from this list, which
     leaves the child's own list as it is.
  5. **Running**: commands and dev servers, for how long, and a server's address,
     which opens it. Pressing a command opens its terminal, or the file its
     output goes to, at its end and followed while the end is in view. A row with
     neither is plain text.
  6. **Child sessions**, a line each, with the finished ones in one row.

  A line in `border` stands between the sections, and one folds at its heading.
  What has a panel on show says Open, and
  pressing it goes there. The terminal keeps its capsules (§5).
- **A file's changes** (`FileChanges`) are its panel's body when it is opened from
  Changed files: each edit as the chat draws a diff, the latest first, under the
  name of the session that made it and the time, a line in `border` between two.
  **Changes** stands in the header's switch before the ways to show the file: Preview,
  Source and Edit for a document, File for any other. There is no switch while
  the file is not there. A file opened from anywhere else, by `desktop_arrange` too, has no Changes. What a
  record no longer holds is said in one line at the end.
- **One column** in the middle of the chat, set in `text-chat`. Beside a side it
  is no wider than 1016: words run no wider than 700, and code, tables, diffs and
  the message box take all of it. Without a side, words, lists and what the user
  says keep one measure of 756 in the middle, and what gains from room reaches out
  of it evenly on both sides, to 1136 at most (`chat.css`): code, diffs and the
  message box all the way, and a table, pictures and a tool's output as far as they
  need. A heading stands with the words, whatever is under it. As a side comes or
  goes, what is being read stays where it is. What the user says is at the right on
  `message`, 85% of the column and 700 at most, with a sheet's corners, its pictures over
  its words in the one bubble. An answer has the agent's mark, its name in
  `text-heading` and the time over it, once a turn. No
  HTML of a conversation is drawn: its Markdown becomes the app's own elements.
  A file a message names is a link like one to the web, and opens beside the session.
  So are the words a plugin gives a page the session is about ("API-12"), wherever
  they stand as a word and are not code.
- **What the agent did** is one line in `text-secondary` and `fg-muted` behind a
  chevron: "Read 4 files", "Edited Player.tsx and trim.ts". It opens in place, and
  stays where it was pressed. An edit opens onto its diff on `canvas`, as code
  stands on it, one column of numbers, then the sign, then the line, which wraps.
  "Started 3 child sessions" opens onto their names, and a press on one goes to it;
  a single one is named in the line itself.
- **While it works** an open ring turns under the last row beside "Working" and
  how long. A session on a local model says instead what comes before the
  answer: "Waiting for" or "Loading" and the model's name, then "Reading your
  message" with how far that is in mono. Its ring is in `fg` on a `fill-strong`
  track: a quarter that turns, or filled as far as the message is read. The
  phone says the same.
- **An artifact** is a row with its mark, title and version. It opens at that
  version, and reads Deleted once it is gone.
- **The message box** is one field with a sheet's corners, which says whom it
  writes to ("Message CI cache"): `/`, a picture, a file
  on this PC, the text, Stop in danger while the agent works, the microphone (§4), and Send. The glyphs
  are 20 in buttons of 32 and stay on its last line as the text grows. Send has the main fill once there is
  something to send, and `fill` while the agent asks, as the answer is then the one
  main action. Commands float over the box. Enter sends and Shift+Enter breaks a line.
- **Under the box**, in its width, is one line in `text-meta` and `fg-muted`: the
  model, the project and the branch at the left as `Facts`, and "Context 62%" at
  the right, whole at any width. From 80% on it is in `warn`, from 90% in
  `danger`. It is the share the agent's own screen gives, for Claude Code of the
  size it compacts at. Where that size is not known it is the tokens used,
  "Context 84k". The phone has the model and the context there.
- **A request** stands on `fill-faint`, in the side or over the box: who wants to do what, the
  command or the diff, then Allow once and Deny. One that is higher than its room
  has a down mark until its end is in sight.
- **Reading.** At its end it follows what comes. Anywhere else the first row on
  show stays where it is, whatever comes in or opens, and Jump to latest floats at
  its foot with how much is new. Only the rows near the view are drawn.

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
  fills a panel's body edge to edge under its header. What Floti draws on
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
- The card's hairline edge and its corners are what make a foreign surface
  belong; the sandbox strip marks the seam.

## 7. Do / Don't

Do:

- A card for the sidebar and for each panel, and one line between two parts of a card
- One main button in view; every other action ordinary or quiet
- The shared component of §4 before an element of your own
- A mark's shape as well as its colour for a state
- Mono for machine data: paths, branches, hashes, costs, sizes
- Two-line rows in a pane's list: name above, facts below, counts pinned right
- One line per group and per session in the sidebar
- Tabular numerals everywhere a number can change

Don't:

- No outline on a button, a tag or a segmented control
- No fill on a control at rest that is not main, ordinary, chosen or held
- No box round a section or a group of settings, and no card in a card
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
- No literal radius or gutter (`rounded-[5px]`, `gap-2` between panels) -
  the shape settings cannot reach a number written at the call site
