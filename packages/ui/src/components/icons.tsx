import type { JSX, SVGProps } from 'react'
import { backendName } from '@floti/core/types'
import { FLOTI_MARK_PATH, FLOTI_MARK_VIEWBOX } from './flotiMark'

/**
 * Hand-rolled rather than an icon package: the shell needs eight glyphs, and
 * they are drawn on a 16-unit grid with a 1.5 stroke so they sit on the same
 * optical weight as 13px Segoe UI text. An icon font or a 300-icon dependency
 * would be more code shipped than drawn.
 */

type IconProps = SVGProps<SVGSVGElement>

function Icon({ children, ...props }: IconProps): JSX.Element {
  return (
    <svg
      viewBox="0 0 16 16"
      width="14"
      height="14"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
      {...props}
    >
      {children}
    </svg>
  )
}

export function BranchIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <circle cx="4.5" cy="3.5" r="1.75" />
      <circle cx="4.5" cy="12.5" r="1.75" />
      <circle cx="11.5" cy="5.5" r="1.75" />
      <path d="M4.5 5.25v5.5" />
      <path d="M11.5 7.25c0 2-1.6 3.1-3.4 3.4-1.4.25-2.6.6-3.6 1.35" />
    </Icon>
  )
}

export function WorkspaceIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M2.5 5.5 8 2.5l5.5 3v5L8 13.5l-5.5-3z" />
      <path d="M8 8 2.5 5.5M8 8l5.5-2.5M8 8v5.5" />
    </Icon>
  )
}

export function RepoIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M3.5 3.25A1.25 1.25 0 0 1 4.75 2h7.75v9.5H4.75a1.25 1.25 0 0 0-1.25 1.25z" />
      <path d="M3.5 12.75A1.25 1.25 0 0 0 4.75 14h7.75v-2.5" />
    </Icon>
  )
}

export function FolderIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M2 4.75A1.25 1.25 0 0 1 3.25 3.5h2.4c.4 0 .78.19 1.01.51l.68.94h5.41A1.25 1.25 0 0 1 14 6.2v5.05a1.25 1.25 0 0 1-1.25 1.25h-9.5A1.25 1.25 0 0 1 2 11.25z" />
    </Icon>
  )
}

/** A folder with a plus: add a folder to scan, beside the plain plus that starts a session. */
export function FolderPlusIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M7.25 12.5h-4A1.25 1.25 0 0 1 2 11.25v-6.5A1.25 1.25 0 0 1 3.25 3.5h2.4c.4 0 .78.19 1.01.51l.68.94h5.41A1.25 1.25 0 0 1 14 6.2v1.55" />
      <path d="M11.75 9.5v4.5M9.5 11.75H14" />
    </Icon>
  )
}

export function SparkIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M8 2.25 9.4 6.1 13.25 7.5 9.4 8.9 8 12.75 6.6 8.9 2.75 7.5 6.6 6.1z" />
    </Icon>
  )
}

export function AgentIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <rect x="3" y="5" width="10" height="7.5" rx="2" />
      <path d="M8 2.5V5" />
      <circle cx="6.25" cy="8.5" r=".75" fill="currentColor" stroke="none" />
      <circle cx="9.75" cy="8.5" r=".75" fill="currentColor" stroke="none" />
    </Icon>
  )
}

/**
 * One of Floti's agents, the named definitions a session is started as: a
 * card with a figure on it. Claude Code's own agents are Subagents, drawn
 * with `AgentIcon`.
 */
export function AgentCardIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <rect x="2.25" y="3.25" width="11.5" height="9.5" rx="1.5" />
      <circle cx="6.1" cy="6.9" r="1.35" />
      <path d="M4 10.7c.4-1 1.2-1.6 2.1-1.6s1.7.6 2.1 1.6" />
      <path d="M9.75 6.6h2.2M9.75 9.1h2.2" />
    </Icon>
  )
}

/** A workflow: one script fanning work out to several agents. */
export function WorkflowIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <circle cx="4" cy="8" r="1.75" />
      <circle cx="12" cy="4" r="1.75" />
      <circle cx="12" cy="12" r="1.75" />
      <path d="M5.6 7.2 10.4 4.8M5.6 8.8l4.8 2.4" />
    </Icon>
  )
}

export function CommandIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M4 5.5 6.75 8 4 10.5" />
      <path d="M8.5 10.75h3.5" />
    </Icon>
  )
}

export function RefreshIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M13.25 8a5.25 5.25 0 1 1-1.62-3.79" />
      <path d="M13.5 2.75v3h-3" />
    </Icon>
  )
}

export function PlusIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M8 3.5v9M3.5 8h9" />
    </Icon>
  )
}

/** A drag handle: two columns of dots, for a row that is dragged into its order. */
export function GripIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M6 4h.01M10 4h.01M6 8h.01M10 8h.01M6 12h.01M10 12h.01" strokeWidth={2.2} />
    </Icon>
  )
}

export function CloseIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M4.25 4.25l7.5 7.5M11.75 4.25l-7.5 7.5" />
    </Icon>
  )
}

export function SunIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <circle cx="8" cy="8" r="3" />
      <path d="M8 1.75v1.5M8 12.75v1.5M1.75 8h1.5M12.75 8h1.5M3.6 3.6l1.06 1.06M11.34 11.34l1.06 1.06M12.4 3.6l-1.06 1.06M4.66 11.34L3.6 12.4" />
    </Icon>
  )
}

export function MoonIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M13 9.6A5.5 5.5 0 0 1 6.4 3a5.75 5.75 0 1 0 6.6 6.6z" />
    </Icon>
  )
}

/** Ahead/behind markers. Drawn rather than typed as U+2191/U+2193, whose stems
 * render about a pixel wide at 11px and read as stray punctuation next to a
 * digit. */
export function AheadIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M8 12.5V4M4.5 7.5 8 4l3.5 3.5" />
    </Icon>
  )
}

export function BehindIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M8 3.5V12M4.5 8.5 8 12l3.5-3.5" />
    </Icon>
  )
}

export function DirtyIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <circle cx="8" cy="8" r="2.75" fill="currentColor" stroke="none" />
    </Icon>
  )
}

/** The launch affordance. A prompt caret, not a media "play" triangle. */
export function TerminalIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <rect x="1.75" y="2.75" width="12.5" height="10.5" rx="1.5" />
      <path d="M4.75 6.5 6.75 8.25l-2 1.75" />
      <path d="M8.75 10.25h3" />
    </Icon>
  )
}

/**
 * A command a session ran as a child, in the Sessions tree: a screen with a
 * prompt, where an agent has its state dot. Its own drawing on a 12-unit grid
 * and shown at 12px, so a unit is a pixel and the screen is 10 x 8.5 of them
 * with a 1.25 stroke - not `TerminalIcon` scaled down, whose strokes would thin
 * to 1.125px and whose screen would shrink to about 9.4 x 7.9.
 */
export function CommandChildIcon(props: IconProps): JSX.Element {
  return (
    <Icon viewBox="0 0 12 12" width="12" height="12" strokeWidth="1.25" {...props}>
      <rect x="1" y="1.75" width="10" height="8.5" rx="1.5" />
      <path d="M3.5 4.6l1.7 1.4-1.7 1.4" />
      <path d="M6.4 7.6h2.1" />
    </Icon>
  )
}

export function MonitorIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <rect x="2" y="3" width="12" height="8" rx="1.25" />
      <path d="M6 13.5h4M8 11v2.5" />
    </Icon>
  )
}

/** A host on another computer: two stacked units of a server. */
export function ServerIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <rect x="2.5" y="2.5" width="11" height="4.5" rx="1" />
      <rect x="2.5" y="9" width="11" height="4.5" rx="1" />
      <path d="M5 4.75h.01M5 11.25h.01" />
    </Icon>
  )
}

/** A profile: stacked planes, because a profile is repos composed into one. */
export function LayersIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M8 1.75 2 5l6 3.25L14 5z" />
      <path d="m2.75 8 5.25 2.85L13.25 8" />
      <path d="m2.75 11 5.25 2.85L13.25 11" />
    </Icon>
  )
}

/** Session history: a clock with the hands set back. */
export function HistoryIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M2.75 8a5.25 5.25 0 1 0 1.62-3.79" />
      <path d="M2.5 2.75v3h3" />
      <path d="M8 5.25V8l2 1.25" />
    </Icon>
  )
}

/** Resume: the prompt caret of TerminalIcon, pointed back into a conversation. */
export function ResumeIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M13.25 8a5.25 5.25 0 1 0-1.62 3.79" />
      <path d="M13.5 12.75v-3h-3" />
      <path d="M6.75 5.75 10 8l-3.25 2.25z" />
    </Icon>
  )
}

/** A search field's glyph. */
export function SearchIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <circle cx="7" cy="7" r="4.25" />
      <path d="m10.25 10.25 3 3" />
    </Icon>
  )
}

/** Data files: sliders, because a data file is a set of knobs with values. */
export function SlidersIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M2.75 4.5h10.5M2.75 11.5h10.5" />
      <circle cx="6" cy="4.5" r="1.75" />
      <circle cx="10.5" cy="11.5" r="1.75" />
    </Icon>
  )
}

/**
 * Floti's own settings: a gear, which is the one glyph nobody has to learn.
 *
 * Not `SlidersIcon`, which marks data files. Eight teeth drawn as a stroked
 * ring with radial ticks rather than a filled cog: at 14px a cog outline turns
 * to mush, and this sits at the same optical weight as its neighbours in the
 * title bar.
 */
export function GearIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      {/* A cog with its teeth cut into the rim, drawn on a 24-unit grid and
          scaled onto this one - the stroke is 1.5x there so it lands on the
          same weight as every other glyph here, the rail's thinner one
          included. The ring-and-spokes it replaces read as a blob at rail
          size: spokes off a circle are a sun, not a gear. */}
      <g transform="scale(0.6667)" strokeWidth={Number(props.strokeWidth ?? 1.5) * 1.5}>
        <path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z" />
        <circle cx="12" cy="12" r="3" />
      </g>
    </Icon>
  )
}

/** A plain document, for CLAUDE.md and anything else read as prose. */
export function DocIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M3.5 2.75h5l4 4v6.5a.75.75 0 0 1-.75.75h-8.25a.75.75 0 0 1-.75-.75V3.5a.75.75 0 0 1 .75-.75z" />
      <path d="M8.5 2.75v4h4" />
    </Icon>
  )
}

/** An MCP server: a plug, since the thing being configured is a connection. */
export function PlugIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M6 2.25v3.5M10 2.25v3.5" />
      <path d="M3.75 5.75h8.5v2a4.25 4.25 0 0 1-8.5 0z" />
      <path d="M8 12v1.75" />
    </Icon>
  )
}

/** The health panel. A pulse line, not a cross - nothing here is medical. */
export function PulseIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M1.75 8h3l1.5-4 3 8 1.5-4h3.5" />
    </Icon>
  )
}

/** A hook, for the `hooks/` group. */
export function HookIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M8 2.25v6.5a2.5 2.5 0 0 1-5 0" />
      <path d="M6 4.25 8 2.25l2 2" />
      <circle cx="8" cy="12.75" r="1.25" />
    </Icon>
  )
}

export function CheckIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="m3.25 8.5 3 3 6.5-7" />
    </Icon>
  )
}

/** A warning that is not an error: the file is fine, the situation is not. */
export function WarnIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M8 2.5 14.25 13.25H1.75z" />
      <path d="M8 6.5v3.25" />
      <circle cx="8" cy="11.5" r=".6" fill="currentColor" stroke="none" />
    </Icon>
  )
}

/** Restore a snapshot: an arrow turning back on itself. */
export function RestoreIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M2.75 8a5.25 5.25 0 1 0 1.62-3.79" />
      <path d="M2.5 2.75v3h3" />
    </Icon>
  )
}

export function SaveIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M3 3.5A.5.5 0 0 1 3.5 3h7l2.5 2.5v7a.5.5 0 0 1-.5.5h-9a.5.5 0 0 1-.5-.5z" />
      <path d="M5.25 3v3.25h5V3" />
      <path d="M5.25 13V9.75h5.5V13" />
    </Icon>
  )
}

export function PinIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M6 2.25h4l-.5 3.5 2 2.25H4.5l2-2.25z" />
      <path d="M8 8v5.75" />
    </Icon>
  )
}

export function PencilIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M11.25 2.75 13.25 4.75 5.5 12.5 2.75 13.25 3.5 10.5z" />
      <path d="m9.75 4.25 2 2" />
    </Icon>
  )
}

export function TrashIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M2.75 4.25h10.5" />
      <path d="M6.25 4.25V2.75h3.5v1.5" />
      <path d="M4.25 4.25 5 13.25h6l.75-9" />
    </Icon>
  )
}

/** Import and export, distinguished by the arrow's direction against the tray. */
export function ImportIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M8 2.25v7" />
      <path d="M5 6.25 8 9.25l3-3" />
      <path d="M2.75 11.25v1.5c0 .28.22.5.5.5h9.5a.5.5 0 0 0 .5-.5v-1.5" />
    </Icon>
  )
}

export function ExportIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M8 9.25v-7" />
      <path d="M5 5.25 8 2.25l3 3" />
      <path d="M2.75 11.25v1.5c0 .28.22.5.5.5h9.5a.5.5 0 0 0 .5-.5v-1.5" />
    </Icon>
  )
}

/** The content viewer's own glyphs (M6). */
export function BookIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M2.75 3.25A1.5 1.5 0 0 1 4.25 2H7.5v11H4.25a1.5 1.5 0 0 0-1.5 1.25z" />
      <path d="M13.25 3.25A1.5 1.5 0 0 0 11.75 2H8.5v11h3.25a1.5 1.5 0 0 1 1.5 1.25z" />
    </Icon>
  )
}

/** An HTML artifact: a document with a frame around it rather than lines on it. */
export function ArtifactIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <rect x="2.25" y="3" width="11.5" height="10" rx="1.5" />
      <path d="M2.25 6h11.5" />
      <path d="M4.25 4.5h.01M6 4.5h.01" />
    </Icon>
  )
}

/** A pane taking the whole window: four corners pointing out. */
export function MaximizeIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M9.5 2.5h4v4M6.5 13.5h-4v-4M13.5 2.5 9 7M2.5 13.5 7 9" />
    </Icon>
  )
}

/** The same corners pointing in: the window gives the panes back. */
export function UnmaximizeIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M13.5 6.5h-4v-4M2.5 9.5h4v4M9.5 6.5 14 2M6.5 9.5 2 14" />
    </Icon>
  )
}

/** The split editor/preview toggle. */
export function SplitIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <rect x="2.25" y="3" width="11.5" height="10" rx="1.5" />
      <path d="M8 3v10" />
    </Icon>
  )
}

export function EyeIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M1.5 8s2.4-4.25 6.5-4.25S14.5 8 14.5 8s-2.4 4.25-6.5 4.25S1.5 8 1.5 8z" />
      <circle cx="8" cy="8" r="1.75" />
    </Icon>
  )
}

/** A secret: a key's bow and its bit. */
export function KeyIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <circle cx="5.25" cy="10.75" r="2.75" />
      <path d="M7.25 8.75 13 3" />
      <path d="m11.25 4.75 1.5 1.5" />
      <path d="m9.75 6.25 1 1" />
    </Icon>
  )
}

/** A wikilink: two nodes joined. */
export function LinkIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M6.75 9.25a2.5 2.5 0 0 0 3.5 0l2-2a2.475 2.475 0 0 0-3.5-3.5l-.75.75" />
      <path d="M9.25 6.75a2.5 2.5 0 0 0-3.5 0l-2 2a2.475 2.475 0 0 0 3.5 3.5l.75-.75" />
    </Icon>
  )
}

/** Table of contents. */
export function ListIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M5.75 4.25h7.5M5.75 8h7.5M5.75 11.75h7.5" />
      <path d="M2.9 4.25h.01M2.9 8h.01M2.9 11.75h.01" />
    </Icon>
  )
}


/**
 * The brand mark: the longship, in one colour.
 *
 * Filled with `currentColor`, so the caller's text token colours it. The app
 * icon is the colour mark in its circle (`assets/brand/mark-colour-circle.svg`,
 * rasterised by `scripts/make-icon.mjs`); this is the bare ship, which holds
 * up in one colour at 16px where the circle and its three colours do not.
 *
 * Vector rather than the .ico the window itself is given: this renders at
 * whatever the display's pixel ratio is, and a 16px bitmap on a 150% monitor is
 * the one place that artwork visibly softens. Below 16px the shields and waves
 * close up, so nothing draws it smaller.
 */
export function FlotiMarkIcon(props: IconProps): JSX.Element {
  return (
    <svg
      viewBox={FLOTI_MARK_VIEWBOX}
      width="16"
      height="16"
      fill="currentColor"
      aria-hidden="true"
      focusable="false"
      {...props}
    >
      <path d={FLOTI_MARK_PATH} />
    </svg>
  )
}

/**
 * Word wrap: a line that runs out of room, turns back, and comes in under
 * itself. The arrow head is what makes it a wrap rather than a paragraph mark -
 * two rules and a hook read as an unordered list at 14px.
 */
export function WrapIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M2.25 4h11.5" />
      <path d="M2.25 12h4" />
      <path d="M2.25 8h9a2.25 2.25 0 0 1 0 4.5H9" />
      <path d="m7.75 10.5-1.5 1.5 1.5 1.5" />
    </Icon>
  )
}

/**
 * The disclosure caret on a collapsible section. Points right; the caller
 * rotates it 90deg when the section is open, so the two states are one glyph
 * turning rather than two glyphs swapping.
 */
export function CaretIcon(props: IconProps): JSX.Element {
  return (
    <Icon strokeWidth="2" {...props}>
      <path d="M6.25 3.5 10.75 8l-4.5 4.5" />
    </Icon>
  )
}

/**
 * The browser pane's glyphs.
 *
 * `GlobeIcon` is the pane's mark and the tab's icon. Back and forward are a
 * mirrored pair rather than one rotated, because a rotation puts the arrowhead
 * on the wrong optical side at 14px. `ExternalIcon` is the handoff to the
 * user's own browser, and `ConsoleIcon` is the chevron-and-caret prompt that
 * says "there is a console under here" without spelling the word.
 */
export function GlobeIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <circle cx="8" cy="8" r="5.25" />
      <path d="M2.75 8h10.5" />
      <path d="M8 2.75c1.4 1.6 2.1 3.4 2.1 5.25S9.4 11.65 8 13.25c-1.4-1.6-2.1-3.4-2.1-5.25S6.6 4.35 8 2.75Z" />
    </Icon>
  )
}

export function BackIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M9.75 3.5 5.25 8l4.5 4.5" />
    </Icon>
  )
}

export function ForwardIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M6.25 3.5 10.75 8l-4.5 4.5" />
    </Icon>
  )
}

export function ExternalIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M9.5 3h3.5v3.5" />
      <path d="M13 3 7.75 8.25" />
      <path d="M11.5 9.5v2.75a1 1 0 0 1-1 1h-6.75a1 1 0 0 1-1-1V5.5a1 1 0 0 1 1-1H6.5" />
    </Icon>
  )
}

export function ConsoleIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <rect x="2.25" y="3.25" width="11.5" height="9.5" rx="1.25" />
      <path d="M5 6.75 6.75 8.5 5 10.25" />
      <path d="M8.75 10.25h2.5" />
    </Icon>
  )
}

/** `</>`, for the per-view DevTools - the first one in Floti. */
export function DevToolsIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M5.75 5.25 3 8l2.75 2.75" />
      <path d="M10.25 5.25 13 8l-2.75 2.75" />
      <path d="M9 3.75 7 12.25" />
    </Icon>
  )
}

/** Two angle brackets: hand this to VS Code, the editor a file is edited in. */
export function CodeIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M5.5 4.5 2 8l3.5 3.5" />
      <path d="M10.5 4.5 14 8l-3.5 3.5" />
    </Icon>
  )
}

/** One page over another: copy, as every app on this platform draws it. */
export function CopyIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <rect x="5.5" y="5.5" width="8" height="8" rx="1.25" />
      <path d="M10.5 5.5V3.75a1.25 1.25 0 0 0-1.25-1.25h-5.5A1.25 1.25 0 0 0 2.5 3.75v5.5a1.25 1.25 0 0 0 1.25 1.25H5.5" />
    </Icon>
  )
}

/** A box with an arrow leaving it: sharing a page with a session. */
export function ShareIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <path d="M3.25 8.5v4a1 1 0 0 0 1 1h7.5a1 1 0 0 0 1-1v-4" />
      <path d="M8 2.5v7.25" />
      <path d="M5.5 5 8 2.5 10.5 5" />
    </Icon>
  )
}

/** Three dots in a row: the browser bar's overflow menu. Filled, so they read at 14px. */
export function MoreIcon(props: IconProps): JSX.Element {
  return (
    <Icon {...props}>
      <circle cx="3.75" cy="8" r="0.6" fill="currentColor" />
      <circle cx="8" cy="8" r="0.6" fill="currentColor" />
      <circle cx="12.25" cy="8" r="0.6" fill="currentColor" />
    </Icon>
  )
}

// The programs' marks: simple-icons (CC0), claude.svg at 16.40.0 and openai.svg at 13.21.0.
// Antigravity: simple-icons has none (checked at 16.41.0), so its own published logo,
// the silhouette in https://antigravity.google/favicon.svg (Google's brand artwork,
// no licence published; used nominatively to name the program, as the others are),
// taken without the favicon's gradient fill and drawn in `currentColor`. Its
// coordinates are on the favicon's grid, so its viewBox is its own.
const CLAUDE_MARK_PATH =
  'm4.7144 15.9555 4.7174-2.6471.079-.2307-.079-.1275h-.2307l-.7893-.0486-2.6956-.0729-2.3375-.0971-2.2646-.1214-.5707-.1215-.5343-.7042.0546-.3522.4797-.3218.686.0608 1.5179.1032 2.2767.1578 1.6514.0972 2.4468.255h.3886l.0546-.1579-.1336-.0971-.1032-.0972L6.973 9.8356l-2.55-1.6879-1.3356-.9714-.7225-.4918-.3643-.4614-.1578-1.0078.6557-.7225.8803.0607.2246.0607.8925.686 1.9064 1.4754 2.4893 1.8336.3643.3035.1457-.1032.0182-.0728-.164-.2733-1.3539-2.4467-1.445-2.4893-.6435-1.032-.17-.6194c-.0607-.255-.1032-.4674-.1032-.7285L6.287.1335 6.6997 0l.9957.1336.419.3642.6192 1.4147 1.0018 2.2282 1.5543 3.0296.4553.8985.2429.8318.091.255h.1579v-.1457l.1275-1.706.2368-2.0947.2307-2.6957.0789-.7589.3764-.9107.7468-.4918.5828.2793.4797.686-.0668.4433-.2853 1.8517-.5586 2.9021-.3643 1.9429h.2125l.2429-.2429.9835-1.3053 1.6514-2.0643.7286-.8196.85-.9046.5464-.4311h1.0321l.759 1.1293-.34 1.1657-1.0625 1.3478-.8804 1.1414-1.2628 1.7-.7893 1.36.0729.1093.1882-.0183 2.8535-.607 1.5421-.2794 1.8396-.3157.8318.3886.091.3946-.3278.8075-1.967.4857-2.3072.4614-3.4364.8136-.0425.0304.0486.0607 1.5482.1457.6618.0364h1.621l3.0175.2247.7892.522.4736.6376-.079.4857-1.2142.6193-1.6393-.3886-3.825-.9107-1.3113-.3279h-.1822v.1093l1.0929 1.0686 2.0035 1.8092 2.5075 2.3314.1275.5768-.3218.4554-.34-.0486-2.2039-1.6575-.85-.7468-1.9246-1.621h-.1275v.17l.4432.6496 2.3436 3.5214.1214 1.0807-.17.3521-.6071.2125-.6679-.1214-1.3721-1.9246L14.38 17.959l-1.1414-1.9428-.1397.079-.674 7.2552-.3156.3703-.7286.2793-.6071-.4614-.3218-.7468.3218-1.4753.3886-1.9246.3157-1.53.2853-1.9004.17-.6314-.0121-.0425-.1397.0182-1.4328 1.9672-2.1796 2.9446-1.7243 1.8456-.4128.164-.7164-.3704.0667-.6618.4008-.5889 2.386-3.0357 1.4389-1.882.929-1.0868-.0062-.1579h-.0546l-6.3385 4.1164-1.1293.1457-.4857-.4554.0608-.7467.2307-.2429 1.9064-1.3114Z'
const OPENAI_MARK_PATH =
  'M22.2819 9.8211a5.9847 5.9847 0 0 0-.5157-4.9108 6.0462 6.0462 0 0 0-6.5098-2.9A6.0651 6.0651 0 0 0 4.9807 4.1818a5.9847 5.9847 0 0 0-3.9977 2.9 6.0462 6.0462 0 0 0 .7427 7.0966 5.98 5.98 0 0 0 .511 4.9107 6.051 6.051 0 0 0 6.5146 2.9001A5.9847 5.9847 0 0 0 13.2599 24a6.0557 6.0557 0 0 0 5.7718-4.2058 5.9894 5.9894 0 0 0 3.9977-2.9001 6.0557 6.0557 0 0 0-.7475-7.0729zm-9.022 12.6081a4.4755 4.4755 0 0 1-2.8764-1.0408l.1419-.0804 4.7783-2.7582a.7948.7948 0 0 0 .3927-.6813v-6.7369l2.02 1.1686a.071.071 0 0 1 .038.052v5.5826a4.504 4.504 0 0 1-4.4945 4.4944zm-9.6607-4.1254a4.4708 4.4708 0 0 1-.5346-3.0137l.142.0852 4.783 2.7582a.7712.7712 0 0 0 .7806 0l5.8428-3.3685v2.3324a.0804.0804 0 0 1-.0332.0615L9.74 19.9502a4.4992 4.4992 0 0 1-6.1408-1.6464zM2.3408 7.8956a4.485 4.485 0 0 1 2.3655-1.9728V11.6a.7664.7664 0 0 0 .3879.6765l5.8144 3.3543-2.0201 1.1685a.0757.0757 0 0 1-.071 0l-4.8303-2.7865A4.504 4.504 0 0 1 2.3408 7.872zm16.5963 3.8558L13.1038 8.364 15.1192 7.2a.0757.0757 0 0 1 .071 0l4.8303 2.7913a4.4944 4.4944 0 0 1-.6765 8.1042v-5.6772a.79.79 0 0 0-.407-.667zm2.0107-3.0231l-.142-.0852-4.7735-2.7818a.7759.7759 0 0 0-.7854 0L9.409 9.2297V6.8974a.0662.0662 0 0 1 .0284-.0615l4.8303-2.7866a4.4992 4.4992 0 0 1 6.6802 4.66zM8.3065 12.863l-2.02-1.1638a.0804.0804 0 0 1-.038-.0567V6.0742a4.4992 4.4992 0 0 1 7.3757-3.4537l-.142.0805L8.704 5.459a.7948.7948 0 0 0-.3927.6813zm1.0976-2.3654l2.602-1.4998 2.6069 1.4998v2.9994l-2.5974 1.4997-2.6067-1.4997Z'

/**
 * Each agent CLI with a brand mark, by the host's backend id: its mark on
 * simple-icons' 24-unit grid and the name it goes by. A Map, so an id the
 * host sends is never looked up on an object's prototype.
 */
const ANTIGRAVITY_MARK_PATH =
  'M89.6992 93.695C94.3659 97.195 101.366 94.8617 94.9492 88.445C75.6992 69.7783 79.7825 18.445 55.8659 18.445C31.9492 18.445 36.0325 69.7783 16.7825 88.445C9.78251 95.445 17.3658 97.195 22.0325 93.695C40.1159 81.445 38.9492 59.8617 55.8659 59.8617C72.7825 59.8617 71.6159 81.445 89.6992 93.695Z'
const SIMPLE_ICONS_GRID = '0 0 24 24'

const BACKEND_MARKS: ReadonlyMap<string, { path: string; name: string; viewBox: string }> = new Map([
  ['claude-code', { path: CLAUDE_MARK_PATH, name: 'Claude Code', viewBox: SIMPLE_ICONS_GRID }],
  ['codex', { path: OPENAI_MARK_PATH, name: 'Codex', viewBox: SIMPLE_ICONS_GRID }],
  ['antigravity', { path: ANTIGRAVITY_MARK_PATH, name: 'Antigravity', viewBox: '13.5 15 84 84' }]
])

/**
 * What a mark stands for, said in words: the name of an agent CLI with a mark,
 * else what `backendName` calls the backend. Tabs, rows and History use it
 * where the mark is drawn and the name is not.
 */
export function agentCliName(backend: string): string {
  return BACKEND_MARKS.get(backend.toLowerCase())?.name ?? backendName(backend)
}

export interface BackendIconProps extends IconProps {
  /** The backend, by the host's id (`claude-code`, `codex`); absent where the host did not say. */
  backend: string | null | undefined
  /**
   * Announces the backend's name (`agentCliName`) where nothing beside the
   * mark names it. Without it the mark is hidden from assistive technology.
   */
  labelled?: boolean | undefined
}

/**
 * The brand mark of the agent CLI a session runs on: Claude's for Claude
 * Code, OpenAI's for Codex, Antigravity's own for Antigravity. One colour, filled with `currentColor`, so the
 * caller's text token colours it and the shapes alone tell them apart. A
 * backend with no mark (one added later, the plain backend running a command
 * line, or none named) draws the generic agent icon.
 */
export function BackendIcon({ backend, labelled = false, ...props }: BackendIconProps): JSX.Element {
  const id = backend?.toLowerCase()
  const mark = id === undefined ? undefined : BACKEND_MARKS.get(id)
  const named = labelled && backend != null
    ? { role: 'img', 'aria-label': agentCliName(backend), 'aria-hidden': false }
    : {}
  if (id === undefined || mark === undefined) {
    return <AgentIcon data-backend-mark="generic" {...props} {...named} />
  }
  return (
    <svg
      viewBox={mark.viewBox}
      width="14"
      height="14"
      fill="currentColor"
      aria-hidden="true"
      focusable="false"
      data-backend-mark={id}
      {...props}
      {...named}
    >
      <path d={mark.path} />
    </svg>
  )
}
