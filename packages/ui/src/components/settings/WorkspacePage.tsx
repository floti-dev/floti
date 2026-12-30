import type { JSX, ReactNode } from 'react'
import { showInFileManager } from '../../lib/platform'
import { Button } from '../Button'
import { Facts } from '../Facts'
import { IconButton } from '../IconButton'
import { CloseIcon, FolderIcon, PlusIcon } from '../icons'
import { Group, RowPlace, UnknownValue } from '../SettingsKit'
import { hostOf, isUnknown, type SettingsPaneProps } from './data'
import { HostedPage } from './HostedPage'
import { labelOf, count, type SettingRow } from './rows'
import { TypedPathField } from './TypedPathField'

export const WORKSPACE_ROWS: readonly SettingRow[] = [
  {
    id: 'scanRoots',
    keys: ['scanRoots'],
    page: 'workspace',
    group: labelOf('scanRoots'),
    label: labelOf('scanRoots'),
    names: ['Folders Floti scans', 'scan', 'repositories', 'add folder'],
    icon: FolderIcon,
    value: (data) => (isUnknown(data) ? null : count(data.roots.length, 'folder'))
  },
  {
    id: 'pinnedProjects',
    keys: ['pinnedProjects'],
    page: 'workspace',
    group: labelOf('pinnedProjects'),
    label: labelOf('pinnedProjects'),
    names: ['favorites', 'unpin'],
    value: (data) => (isUnknown(data) ? null : data.pinnedProjects.length === 0 ? 'None' : count(data.pinnedProjects.length, 'project'))
  },
  {
    id: 'templates',
    keys: [],
    page: 'workspace',
    group: 'Workspace templates',
    label: 'Workspace templates',
    names: ['Manage templates', 'new workspace'],
    shown: (data) => !hostOf(data).remote,
    value: ({ templateCount }) => (templateCount === 0 ? 'None' : count(templateCount, 'template'))
  }
]

/** Settings > Workspace: the folders the picked computer scans, its pinned projects, and this PC's templates. */
export function WorkspacePage({ data }: { data: SettingsPaneProps }): JSX.Element {
  const host = hostOf(data)
  const unknown = isUnknown(data)
  const { roots, projectCount, scanning, onAddRoot, onAddRootPath, onRemoveRoot, pinnedProjects, onUnpinProject } = data
  return (
    <HostedPage data={data} section="workspace">
      <Group
        name="workspace"
        title={labelOf('scanRoots')}
        aside={!unknown && <Facts facts={[count(roots.length, 'folder'), scanning ? 'Scanning…' : count(projectCount, 'project')]} />}
      >
        <RowPlace id="scanRoots">
          {unknown ? (
            <Said>
              <UnknownValue />
            </Said>
          ) : roots.length === 0 ? (
            <Said>Add a folder to find projects and workspaces.</Said>
          ) : (
            <ul className="m-0 list-none p-0">
              {roots.map((root) => (
                <PathRow
                  key={root}
                  path={root}
                  mark={{ 'data-settings-root': root }}
                  remove={{ label: `Stop scanning ${root}`, onClick: () => onRemoveRoot(root), 'data-settings-remove-root': root }}
                />
              ))}
            </ul>
          )}
          {!unknown &&
            (host.remote
              ? onAddRootPath !== undefined && (
                  <div className="py-1.5">
                    <TypedPathField
                      label={`Folder on ${host.name}`}
                      placeholder="Full folder path"
                      action="Add"
                      mark="data-settings-add-root"
                      onPath={onAddRootPath}
                    />
                  </div>
                )
              : (
                  <Button
                    kind={roots.length === 0 ? 'main' : 'quiet'}
                    className={roots.length === 0 ? 'mt-1' : '-ml-2'}
                    data-settings-add-root
                    icon={<PlusIcon width={14} height={14} />}
                    onClick={onAddRoot}
                  >
                    Add folder
                  </Button>
                ))}
        </RowPlace>
      </Group>

      {/* Pins are made on a project's own row. Here the whole set is read at
          once, by its paths, a folder that is gone among them. */}
      <Group name="pinned" title={labelOf('pinnedProjects')}>
        <RowPlace id="pinnedProjects">
          {unknown ? (
            <Said>
              <UnknownValue />
            </Said>
          ) : pinnedProjects.length === 0 ? (
            <Said>Pin projects in New session.</Said>
          ) : (
            <ul className="m-0 list-none p-0">
              {pinnedProjects.map((path) => (
                <PathRow
                  key={path}
                  path={path}
                  mark={{ 'data-settings-pinned': path }}
                  remove={{ label: `Unpin ${path}`, onClick: () => onUnpinProject(path), 'data-settings-unpin': path }}
                />
              ))}
            </ul>
          )}
        </RowPlace>
      </Group>

      {/* This PC's templates: another computer's are chosen and kept in its own New Workspace dialog. */}
      {!host.remote && <Templates data={data} />}
    </HostedPage>
  )
}

const Said = ({ children }: { children: ReactNode }): JSX.Element => (
  <p className="flex min-h-[34px] items-center text-body text-fg-muted">{children}</p>
)

function PathRow({
  path,
  mark,
  remove
}: {
  path: string
  mark: Record<`data-${string}`, string>
  remove: { label: string; onClick: () => void } & Record<`data-${string}`, string>
}): JSX.Element {
  return (
    <li {...mark} className="flex min-h-[34px] items-center gap-2">
      <FolderIcon width={14} height={14} className="shrink-0 text-fg-muted" />
      <span className="min-w-0 flex-1 truncate font-mono text-code text-fg" title={path}>
        {path}
      </span>
      <IconButton size="sm" className="-mr-2" {...remove}>
        <CloseIcon width={12} height={12} />
      </IconButton>
    </li>
  )
}

/**
 * How many templates this PC has and where they are. A template is a folder,
 * edited in the user's own editor, so what is offered is the folder and the
 * manager.
 */
function Templates({ data }: { data: SettingsPaneProps }): JSX.Element {
  const { templateCount: total, templatesDir: dir, onManageTemplates, onRevealTemplates } = data
  return (
    <Group name="templates" title="Workspace templates" aside={total === 0 ? 'No templates' : count(total, 'template')} hint="New workspaces start as copies of these folders.">
      <RowPlace id="templates">
        <div className="flex min-h-[38px] flex-wrap items-center gap-x-2">
          <span title={dir} className="min-w-[160px] flex-1 truncate font-mono text-code text-fg select-text">
            {dir}
          </span>
          <span className="-mr-2 flex shrink-0">
            <Button kind="quiet" data-settings-templates-dir title={showInFileManager()} onClick={onRevealTemplates}>
              Open folder
            </Button>
            <Button kind="quiet" data-settings-manage-templates onClick={onManageTemplates}>
              Manage templates
            </Button>
          </span>
        </div>
      </RowPlace>
    </Group>
  )
}
