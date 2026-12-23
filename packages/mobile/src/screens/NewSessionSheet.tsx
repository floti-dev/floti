import { useEffect, useState } from 'react'
import { BackHandler, Pressable, ScrollView, useWindowDimensions, View } from 'react-native'
import { Button } from '../components/Button'
import { BackendMark, Icon } from '../components/Icon'
import { Section } from '../components/Island'
import { Segments } from '../components/Segments'
import { Sheet } from '../components/Sheet'
import { Text } from '../components/Text'
import { TryAgain } from '../components/TryAgain'
import { awayOf, isLive } from '../hosts/home'
import { needsNewCode } from '../runtime/retries'
import { sameCase, shortPath } from '../launch/choices'
import { choose, chooseOfProgram, type Draft, gridFor, MODE_NAMES, type Plan, requestOf } from '../launch/draft'
import { Folders, type Option, Options } from '../launch/Options'
import { Pick, Picks } from '../launch/Picks'
import { whyAway, whyNotStarted } from '../launch/reasons'
import { type NewSession, useNewSession } from '../launch/useNewSession'
import type { PageProps } from '../navigation/types'
import type { PermissionMode } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { makeStyles, radius, space, TOUCH } from '../theme'

type Picking = 'host' | 'folder' | 'role' | 'profile' | 'program' | 'model' | 'effort' | 'mode'

const TITLES: Record<Picking, string> = {
  host: 'Host',
  folder: 'Folder',
  role: 'Role',
  profile: 'Profile',
  program: 'Program',
  model: 'Model',
  effort: 'Effort',
  mode: 'Permissions'
}

/** More hosts than this are chosen from a list. */
const SIDE_BY_SIDE = 3

/** Starts a session: filled in as the last one was, with each choice a tap away. */
export function NewSessionSheet({ navigation }: PageProps<'NewSession'>) {
  const session = useNewSession()
  const [picking, setPicking] = useState<Picking | null>(null)
  const [more, setMore] = useState(false)
  const [starting, setStarting] = useState(false)
  const [refusal, setRefusal] = useState<string | null>(null)
  const [started, setStarted] = useState<{ hostId: string; sessionId: number; warnings: readonly string[] } | null>(null)
  const { width, height } = useWindowDimensions()
  const { on, plan, keep } = session

  // The phone's own back leaves a list before it leaves the sheet.
  useEffect(() => {
    if (picking === null) return
    const back = BackHandler.addEventListener('hardwareBackPress', () => {
      setPicking(null)
      return true
    })
    return () => back.remove()
  }, [picking])

  if (started) {
    return (
      <Sheet title="Session started">
        {started.warnings.map((warning) => (
          <Text key={warning} size="secondary" tone="warn">
            {warning}
          </Text>
        ))}
        <Button kind="primary" label="Open session" onPress={() => navigation.replace('Session', started)} />
      </Sheet>
    )
  }

  if (picking !== null) {
    return (
      <Sheet title={TITLES[picking]} onBack={() => setPicking(null)}>
        <Picker
          picking={picking}
          session={session}
          onDone={() => {
            setPicking(null)
            setRefusal(null)
          }}
        />
      </Sheet>
    )
  }

  const start = () => {
    if (!on || !plan.folder) return
    const { folder } = plan
    const { host } = on.now
    setStarting(true)
    setRefusal(null)
    on.runtime.request('session:launch', requestOf(plan, folder, gridFor(width, height))).then(
      ({ session: { id }, warnings }) => {
        keep(folder)
        // Closed meanwhile: it is on the home like any other.
        if (!navigation.isFocused()) return
        const opened = { hostId: host.id, sessionId: id }
        if (warnings.length > 0) setStarted({ ...opened, warnings })
        else navigation.replace('Session', opened)
      },
      (error: unknown) => {
        setStarting(false)
        setRefusal(whyNotStarted(error, host))
      }
    )
  }
  return (
    <Form
      session={session}
      more={more}
      onMore={() => setMore(!more)}
      onPick={(what) => {
        if (what === 'folder') session.refreshFolders()
        setPicking(what)
      }}
      onHost={(id) => {
        session.onHost(id)
        setRefusal(null)
      }}
      starting={starting}
      refusal={refusal}
      onStart={start}
      onCancel={() => navigation.goBack()}
    />
  )
}

interface FormProps {
  session: NewSession
  more: boolean
  onMore: () => void
  onPick: (what: Picking) => void
  onHost: (id: string) => void
  starting: boolean
  refusal: string | null
  onStart: () => void
  onCancel: () => void
}

function Form({ session, more, onMore, onPick, onHost, starting, refusal, onStart, onCancel }: FormProps) {
  const styles = useStyles()
  const { height } = useWindowDimensions()
  const { hosts, on, choices, plan, failure } = session
  const away = on ? whyAway(on.now.state, on.now.host) : null
  const known = choices !== null
  const problem = away ?? refusal ?? failure
  return (
    <Sheet title="New session">
      <ScrollView
        nestedScrollEnabled
        style={{ maxHeight: height * 0.62 }}
        contentContainerStyle={styles.form}
        // A choice made while the host is starting one would not be what started.
        pointerEvents={starting ? 'none' : 'auto'}
      >
        {hosts.length > 1 && (
          <Section title="Host">
            {hosts.length <= SIDE_BY_SIDE ? (
              <Segments
                label="Host"
                options={hosts.map(({ host }) => host)}
                chosen={on?.now.host.id ?? null}
                onChoose={onHost}
              />
            ) : (
              <Picks>
                <Pick label="Host" value={on?.now.host.name ?? null} onPress={() => onPick('host')} />
              </Picks>
            )}
          </Section>
        )}
        {(known || away === null) && (
          <>
            <Section title="Folder">
              <FolderButton session={session} onPress={() => onPick('folder')} />
            </Section>
            <Picks>
              <Pick
                label="Role"
                value={known ? (plan.role?.name ?? 'No role') : null}
                none={plan.role === null}
                onPress={() => onPick('role')}
              />
              {plan.command === null && (
                <>
                  <Pick
                    label="Profile"
                    value={known ? (plan.profile?.name ?? 'No profile') : null}
                    none={plan.profile === null}
                    onPress={() => onPick('profile')}
                  />
                  {(!known || plan.programs.length > 1) && (
                    <Pick
                      label="Program"
                      value={known ? (plan.program?.name ?? '') : null}
                      mark={plan.program && <BackendMark backend={plan.program.id} size={15} />}
                      onPress={() => onPick('program')}
                    />
                  )}
                  <Pick
                    label="More"
                    detail="Model, Effort, Permissions"
                    value={known ? (more ? '' : moreOf(plan)) : null}
                    none={plan.model === null && plan.effort === null && plan.mode === null}
                    open={more}
                    onPress={onMore}
                  />
                  {more && known && (
                    <>
                      <Pick inner label="Model" value={plan.model ?? 'Default'} none={plan.model === null} onPress={() => onPick('model')} />
                      {plan.efforts.length > 0 && (
                        <Pick inner label="Effort" value={plan.effort ?? 'Default'} none={plan.effort === null} onPress={() => onPick('effort')} />
                      )}
                      <Pick
                        inner
                        label="Permissions"
                        value={plan.mode === null ? 'Default' : MODE_NAMES[plan.mode]}
                        none={plan.mode === null}
                        onPress={() => onPick('mode')}
                      />
                    </>
                  )}
                </>
              )}
            </Picks>
          </>
        )}
      </ScrollView>
      {problem !== null ? (
        <Problem session={session} away={away !== null} problem={problem} />
      ) : (
        <AlreadyThere session={session} />
      )}
      <View style={styles.actions}>
        <Button
          kind="primary"
          label={starting ? 'Starting…' : 'Start session'}
          disabled={starting || away !== null || !known || plan.folder === null}
          onPress={onStart}
        />
        <Button label="Cancel" onPress={onCancel} />
      </View>
    </Sheet>
  )
}

function FolderButton({ session: { choices, plan }, onPress }: { session: NewSession; onPress: () => void }) {
  const styles = useStyles()
  const { folder } = plan
  const path = folder && shortPath(folder.path, choices?.home ?? null)
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={folder ? `Folder, ${folder.name}, ${path}` : 'Choose a folder'}
      disabled={choices === null}
      onPress={onPress}
      style={({ pressed }) => [styles.folder, pressed && styles.pressed]}
    >
      <Icon name="search" size={17} tone="fgSubtle" />
      <View style={styles.folderText}>
        {folder ? (
          <>
            <Text numberOfLines={1}>{folder.name}</Text>
            <Text size="meta" tone="fgSubtle" mono numberOfLines={1} ellipsizeMode="middle">
              {path}
            </Text>
          </>
        ) : (
          <Text tone="fgSubtle">{choices === null ? 'Loading…' : 'Choose a folder'}</Text>
        )}
      </View>
    </Pressable>
  )
}

/** Why it cannot start, or did not. */
function Problem({ session: { on }, away, problem }: { session: NewSession; away: boolean; problem: string }) {
  const styles = useStyles()
  const why = on && awayOf(on.now.state)
  return (
    <View style={styles.problem} accessibilityLiveRegion="polite">
      <Text size="secondary" tone={away ? 'warn' : 'danger'} selectable>
        {problem}
      </Text>
      {away && on && why && !needsNewCode(why) && <TryAgain state={on.now.state} onPress={() => on.runtime.retry()} />}
    </View>
  )
}

/** Says that a session is running in the folder already: two in one folder change the same files. */
function AlreadyThere({ session: { on, plan } }: { session: NewSession }) {
  const { folder } = plan
  if (!on || !folder || !isLive(on.now)) return null
  const there = on.now.sessions.list.some((each) => each.command === null && sameCase(each.folder) === sameCase(folder.path))
  if (!there) return null
  return (
    <Text size="small" tone="warn">
      {`${folder.name} already has a session.`}
    </Text>
  )
}

function moreOf({ model, effort, mode }: Plan): string {
  const chosen = [model, effort, mode && MODE_NAMES[mode]].filter((each) => each !== null)
  return chosen.length > 0 ? chosen.join(', ') : 'Default'
}

interface PickerProps {
  picking: Picking
  session: NewSession
  onDone: () => void
}

/** The list for one of the choices. */
function Picker({ picking, session, onDone }: PickerProps) {
  const { hosts, on, onHost, draft, setDraft, choices, plan } = session
  const set = (next: Draft) => {
    setDraft(next)
    onDone()
  }
  if (picking === 'host') {
    return (
      <Options
        options={hosts.map(({ host, state }) => {
          const away = whyAway(state, host)
          return { value: host.id, name: host.name, ...(away !== null && { detail: away }) }
        })}
        chosen={on?.now.host.id ?? ''}
        onChoose={(id) => {
          onHost(id)
          onDone()
        }}
      />
    )
  }
  if (!choices) return null
  switch (picking) {
    case 'folder':
      return <Folders choices={choices} chosen={plan.folder} onChoose={(folder) => set(choose(draft, 'folder', folder))} />
    case 'role':
      return (
        <Options<string | null>
          options={[
            { value: null, name: 'No role' },
            ...choices.roles.map(({ name, detail, runs }) => ({ value: name, name, detail, off: runs === null }))
          ]}
          chosen={plan.role?.name ?? null}
          onChoose={(role) => set(choose(draft, 'role', role))}
        />
      )
    case 'profile':
      return (
        <Options<number | null>
          options={[{ value: null, name: 'No profile' }, ...choices.profiles.map(({ id, name }) => ({ value: id, name }))]}
          chosen={plan.profile?.id ?? null}
          onChoose={(profile) => set(choose(draft, 'profile', profile))}
        />
      )
    case 'program':
      return (
        <Options
          options={plan.programs.map(({ id, name }) => ({ value: id, name, backend: id }))}
          chosen={plan.program?.id ?? ''}
          onChoose={(program) => set(choose(draft, 'program', program))}
        />
      )
    case 'model':
      return (
        <Options<string | null>
          options={orDefault(plan.models.map((model) => ({ value: model, name: model })))}
          chosen={plan.model}
          onChoose={(model) => set(chooseOfProgram(draft, plan, { model }))}
        />
      )
    case 'effort':
      return (
        <Options<string | null>
          options={orDefault(plan.efforts.map((effort) => ({ value: effort, name: effort })))}
          chosen={plan.effort}
          onChoose={(effort) => set(chooseOfProgram(draft, plan, { effort }))}
        />
      )
    case 'mode':
      return (
        <Options<PermissionMode | null>
          options={orDefault(plan.modes.map((mode) => ({ value: mode, name: MODE_NAMES[mode] })))}
          chosen={plan.mode}
          onChoose={(mode) => set(choose(draft, 'mode', mode))}
        />
      )
  }
}

/** What nobody chooses is left to the program. */
function orDefault<T extends string>(options: readonly Option<T>[]): readonly Option<T | null>[] {
  return [{ value: null, name: 'Default' }, ...options]
}

const useStyles = makeStyles(({ colors }) => ({
  form: { gap: space.lg },
  folder: {
    minHeight: TOUCH + 6,
    flexDirection: 'row',
    alignItems: 'center',
    gap: space.md,
    paddingHorizontal: 14,
    paddingVertical: 6,
    borderWidth: 1,
    borderColor: colors.border,
    borderRadius: radius.well,
    backgroundColor: colors.surfaceSunken
  },
  folderText: { flex: 1, minWidth: 0 },
  pressed: { backgroundColor: colors.hover },
  problem: { gap: 10 },
  actions: { gap: 10 }
}))
