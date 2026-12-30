import type { JSX } from 'react'
import { showInFileManager } from '../../lib/platform'
import { IconButton } from '../IconButton'
import { Action, Actions, Divider, Group, UnknownValue } from '../SettingsKit'
import { CloseIcon } from '../icons'
import { TypedPathField } from './TypedPathField'
import { isUnknown, THIS_PC, type SettingsHostView, type SettingsPaneProps } from './data'
import { labelOf, NOTHING, count, type SettingRow } from './rows'

export const WORKSPACE_ROWS: readonly SettingRow[] = [
  { id: 'scanRoots', keys: ['scanRoots'], page: 'workspace', group: 'Folders', label: labelOf('scanRoots') },
  { id: 'pinnedProjects', keys: ['pinnedProjects'], page: 'workspace', group: 'Folders', label: labelOf('pinnedProjects') }
]

/** Settings > Workspace: the folders the picked host scans, its pinned projects, and this PC's templates. */
export function WorkspacePage({ data }: { data: SettingsPaneProps }): JSX.Element {
  const host = data.host ?? THIS_PC
  return (
    <>
      <WorkspaceGroup
        host={host}
        unknown={isUnknown(data)}
        roots={data.roots}
        projectCount={data.projectCount}
        scanning={data.scanning}
        onAddRoot={data.onAddRoot}
        onAddRootPath={data.onAddRootPath}
        onRemoveRoot={data.onRemoveRoot}
        pinnedProjects={data.pinnedProjects}
        onUnpinProject={data.onUnpinProject}
      />
      {/* This PC's templates: a host on another computer's are chosen and
          kept in its own New Workspace dialog. */}
      {!host.remote && (
        <TemplatesGroup
          total={data.templateCount}
          dir={data.templatesDir}
          onManage={data.onManageTemplates}
          onReveal={data.onRevealTemplates}
        />
      )}
    </>
  )
}

/** The folders the picked host scans, and the projects pinned out of their workspace there. */
function WorkspaceGroup({
  host,
  unknown,
  roots,
  projectCount,
  scanning,
  onAddRoot,
  onAddRootPath,
  onRemoveRoot,
  pinnedProjects,
  onUnpinProject
}: {
  host: SettingsHostView
  unknown: boolean
  roots: string[]
  projectCount: number
  scanning: boolean
  onAddRoot: () => void
  onAddRootPath: ((path: string) => Promise<string | null>) | undefined
  onRemoveRoot: (path: string) => void
  pinnedProjects: string[]
  onUnpinProject: (path: string) => void
}): JSX.Element {
  return (
    <Group
      name="workspace"
      title="Folders"
      hint={
        unknown
          ? undefined
          : scanning
            ? `${count(roots.length, 'folder')} · scanning…`
            : `${count(roots.length, 'folder')} · ${count(projectCount, 'project')}`
      }
    >
      <p className="text-body text-fg">{labelOf('scanRoots')}</p>
      {unknown ? (
        <p className="mt-1 pb-1">
          <UnknownValue />
        </p>
      ) : roots.length === 0 ? (
        <p className="mt-1 pb-1 text-secondary text-fg-subtle">Add a folder to find projects and workspaces.</p>
      ) : (
        <ul className="mt-1">
          {roots.map((root) => (
            <li
              key={root}
              data-settings-root={root}
              className="flex min-h-[30px] items-center gap-2"
            >
              <span className="min-w-0 flex-1 truncate font-mono text-meta text-fg-muted" title={root}>
                {root}
              </span>
              <IconButton
                size="sm"
                label={`Stop scanning ${root}`}
                data-settings-remove-root={root}
                onClick={() => onRemoveRoot(root)}
                className="hover:text-danger"
              >
                <CloseIcon width={12} height={12} />
              </IconButton>
            </li>
          ))}
        </ul>
      )}

      {!unknown &&
        (host.remote && onAddRootPath !== undefined ? (
          <div className="mt-3">
            <TypedPathField
              label={`Folder on ${host.name}`}
              placeholder={`The full path of a folder on ${host.name}`}
              action="Add"
              mark="data-settings-add-root"
              onPath={onAddRootPath}
            />
          </div>
        ) : (
          !host.remote && (
            <Actions>
              <Action data-settings-add-root onClick={onAddRoot} primary={roots.length === 0}>
                Add a folder
              </Action>
            </Actions>
          )
        ))}

      <Divider />

      {/* Pins are made on the sidebar, on the row of the project being
          pinned - the star is there because that is where the decision is.
          This is where the set is legible all at once, which is what the
          sidebar cannot be: its Pinned section shows a vanished folder as
          one row saying so, and a list of the paths is what says *which*
          path, in a form that can be compared with what is on disk. */}
      <p className="mt-5 mb-2 text-body text-fg">{labelOf('pinnedProjects')}</p>

      {unknown ? (
        <UnknownValue />
      ) : pinnedProjects.length === 0 ? (
        <p className="text-secondary text-fg-subtle">Pin a project in New session.</p>
      ) : (
        <ul>
          {pinnedProjects.map((path) => (
            <li
              key={path}
              data-settings-pinned={path}
              className="flex min-h-[30px] items-center gap-2"
            >
              <span className="min-w-0 flex-1 truncate font-mono text-meta text-fg-muted" title={path}>
                {path}
              </span>
              {/* The roots list above wears the same shape with a danger
                  hover on its ×, and this one deliberately does not:
                  un-scanning a folder takes projects out of the tree, and
                  un-pinning one moves a row back into its workspace. */}
              <IconButton size="sm" label={`Unpin ${path}`} data-settings-unpin={path} onClick={() => onUnpinProject(path)}>
                <CloseIcon width={12} height={12} />
              </IconButton>
            </li>
          ))}
        </ul>
      )}
    </Group>
  )
}

/**
 * The templates this desktop has, and the two ways to reach them.
 *
 * The path is a button rather than a line of text, and that is the group's
 * whole argument for existing beside the manager: **there is no file editor in
 * Floti for these**. A template is a folder, editing one is a job for the editor
 * somebody already has, and a settings group that named the folder without
 * opening it would be describing a destination it declined to take you to.
 *
 * The count is stated rather than the list drawn. Which template is which is
 * the manager's question and the picker's; what belongs here is the one fact
 * Settings is for - whether this desktop has any, and where they are.
 */
function TemplatesGroup({
  total,
  dir,
  onManage,
  onReveal
}: {
  total: number
  dir: string
  onManage: () => void
  onReveal: () => void
}): JSX.Element {
  return (
    <Group
      name="templates"
      title="Workspace templates"
      hint={total === 0 ? 'none yet' : count(total, 'template')}
    >
      <p className="pb-1 text-secondary text-fg-muted">
        A new workspace starts as a copy of one of these folders.
      </p>

      <button
        type="button"
        data-settings-templates-dir
        onClick={onReveal}
        title={`${showInFileManager()}: ${dir}`}
        className="-mx-2 mt-1 block max-w-[calc(100%+16px)] truncate rounded-raised px-2 py-1 text-left font-mono text-meta text-fg-muted transition-colors hover:bg-fill-faint hover:text-fg active:bg-fill"
      >
        {dir === '' ? NOTHING : dir}
      </button>

      <Actions>
        <Action data-settings-manage-templates onClick={onManage} primary={total === 0}>
          Manage templates
        </Action>
      </Actions>
    </Group>
  )
}
