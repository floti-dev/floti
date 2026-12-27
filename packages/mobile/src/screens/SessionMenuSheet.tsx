import { useState } from 'react'
import type { NotifyLevel } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Linking, ScrollView, useWindowDimensions, View } from 'react-native'
import { Button, Buttons } from '../components/Button'
import { Field } from '../components/Field'
import { BackendMark, Icon } from '../components/Icon'
import { Fact, Island } from '../components/Island'
import { glyphTone, STATE_TONES, STATE_WORDS } from '../components/Marks'
import { MenuItem } from '../components/MenuItem'
import { Sheet } from '../components/Sheet'
import { Text } from '../components/Text'
import { useCopy } from '../components/useCopy'
import { useHost, useHostDetails, useHostSession, useHostState, useStore } from '../hosts'
import { addToGroup, isInGroup, joinable } from '../hosts/groups'
import { calledOf } from '../hosts/home'
import { type Ending, endingOf, listed } from '../launch/ending'
import { Options } from '../launch/Options'
import { whyAway, whyFailed } from '../launch/reasons'
import { groupUnder, pagesOfEnded } from '../navigation/ended'
import type { PageProps } from '../navigation/types'
import { LEVEL_NAMES, levelsOf } from '../notify/levels'
import type { Host, HostRuntime, HostSession } from '../runtime/types'
import { type ServerShare, serversOf, SHARE_WORDS, wordOf } from '../session/shares'
import { useShares } from '../session/useShares'
import { control, makeStyles, space } from '../theme'

/** What the menu goes on to ask. */
type Asking = 'end' | 'rename' | 'notify' | 'group' | { readonly server: ServerShare }

/** What can be done with a session, from its page or its row in the list. */
export function SessionMenuSheet({ navigation, route }: PageProps<'SessionMenu'>) {
  const { hostId, sessionId } = route.params
  const runtime = useHost(hostId)
  const host = useHostDetails(runtime)
  const now = useHostSession(runtime, sessionId)
  // It stays while the sheet closes over a session that is gone.
  const [session] = useState(now)
  const [asking, setAsking] = useState<Asking | null>(null)
  const close = () => navigation.goBack()
  if (!runtime || !host || !session) {
    return (
      <Sheet title="This session has ended">
        <Buttons>
          <Button label="Close" onPress={close} />
        </Buttons>
      </Sheet>
    )
  }
  if (asking === 'rename') {
    return (
      <RenameSession
        runtime={runtime}
        host={host}
        session={session}
        gone={now === null}
        onCancel={close}
        onRenamed={() => {
          if (navigation.isFocused()) close()
        }}
      />
    )
  }
  if (asking === 'notify') {
    return (
      <SessionLevel
        runtime={runtime}
        host={host}
        session={now ?? session}
        gone={now === null}
        onBack={() => setAsking(null)}
        onChosen={() => {
          if (navigation.isFocused()) close()
        }}
      />
    )
  }
  if (asking === 'group') {
    return (
      <AddToGroup
        runtime={runtime}
        host={host}
        session={now ?? session}
        gone={now === null}
        onBack={() => setAsking(null)}
        onNew={(thread) => navigation.replace('NewGroup', { hostId, session: thread })}
        onAdded={() => {
          if (navigation.isFocused()) close()
        }}
      />
    )
  }
  if (asking === 'end') {
    return (
      <EndSession
        runtime={runtime}
        host={host}
        session={session}
        gone={now === null}
        onCancel={close}
        // The sheet goes, unless the user closed it meanwhile, and the session's page where it is under it.
        onEnded={() => {
          if (!navigation.isFocused()) return
          const pages = pagesOfEnded(navigation.getState().routes, hostId, sessionId)
          const { parentId } = session
          const group = groupUnder(navigation.getState().routes, hostId)
          // A child was one of the pages of its parent, which is gone back to.
          if (pages > 1 && parentId !== null && runtime.sessions.get().list.some(({ id }) => id === parentId)) {
            navigation.popTo('Session', { hostId, sessionId: parentId, group })
            // The rest of its group stays open.
          } else navigation.pop(group === undefined ? pages : 1)
        }}
      />
    )
  }
  if (asking !== null) {
    return (
      <ServerLink
        runtime={runtime}
        host={host}
        session={now ?? session}
        gone={now === null}
        server={asking.server}
        onBack={() => setAsking(null)}
      />
    )
  }
  return (
    <Menu
      runtime={runtime}
      host={host}
      session={now ?? session}
      gone={now === null}
      onAsk={setAsking}
      group={groupUnder(navigation.getState().routes, hostId) ?? null}
      onGroup={(group) => navigation.replace('GroupMenu', { hostId, group })}
    />
  )
}

interface MenuProps {
  runtime: HostRuntime
  host: Host
  session: HostSession
  gone: boolean
}

interface MainMenuProps extends MenuProps {
  onAsk: (what: Asking) => void
  /** The group whose pages it was opened from. */
  group: string | null
  onGroup: (group: string) => void
}

function Menu({ runtime, host, session, gone, onAsk, group, onGroup }: MainMenuProps) {
  const { groups } = useStore(runtime.panels)
  const inGroup = groups?.find(({ id }) => id === group)
  const state = useHostState(runtime)
  const away = state && whyAway(state, host)
  const off = gone || away !== null
  const servers = serversOf(useShares(runtime), useStore(runtime.sessions).list, session.id)
  return (
    <Sheet title={calledOf(session)}>
      <Island>
        <Fact label="Host" value={host.name} />
        <Fact label="Folder" value={session.folder} />
        {session.branch !== null && <Fact label="Branch" value={session.branch} />}
      </Island>
      <View>
        <MenuItem icon="pencil" label="Rename" off={off} onPress={() => onAsk('rename')} />
        {session.notify && (
          <MenuItem
            icon="bell"
            label="Notifications"
            value={LEVEL_NAMES[session.notify.level]}
            off={off}
            onPress={() => onAsk('notify')}
          />
        )}
        {servers.map((server) => (
          <MenuItem
            key={`${server.session}:${server.port}`}
            icon="link"
            label={`Port ${server.port}`}
            value={wordOf(server)}
            off={off}
            onPress={() => onAsk({ server })}
          />
        ))}
        {inGroup && <MenuItem icon="group" label="Group" value={inGroup.name} onPress={() => onGroup(inGroup.id)} />}
        {groups !== null && joinable([session]).length > 0 && <MenuItem icon="plus" label="Add to group" off={off} onPress={() => onAsk('group')} />}
        <MenuItem icon="stop" label="End session" tone="danger" off={off} onPress={() => onAsk('end')} />
        {off && (
          <Text size="small" tone="fgMuted">
            {away ?? 'This session has ended.'}
          </Text>
        )}
      </View>
    </Sheet>
  )
}

interface AddToGroupProps extends MenuProps {
  onBack: () => void
  /** Makes a group with the session, which is `thread`, in it. */
  onNew: (thread: string) => void
  onAdded: () => void
}

/** The groups the session can be put in, and a new one. */
function AddToGroup({ runtime, host, session, gone, onBack, onNew, onAdded }: AddToGroupProps) {
  const { height } = useWindowDimensions()
  const state = useHostState(runtime)
  const panels = useStore(runtime.panels)
  const [saving, setSaving] = useState(false)
  const [refusal, setRefusal] = useState<string | null>(null)
  const away = state && whyAway(state, host)
  const { thread } = session
  const problem = gone ? 'This session has ended.' : (away ?? refusal)
  if (thread === undefined) return null
  const off = saving || gone || away !== null
  const add = (group: string) => {
    setSaving(true)
    setRefusal(null)
    addToGroup(runtime, group, thread).then(onAdded, (error: unknown) => {
      setSaving(false)
      setRefusal(whyFailed(error, host))
    })
  }
  return (
    <Sheet title="Add to group" detail={calledOf(session)} onBack={onBack}>
      <ScrollView nestedScrollEnabled style={{ maxHeight: height * 0.5, marginHorizontal: -space.xl }} contentContainerStyle={{ paddingHorizontal: space.xl }}>
        {(panels.groups ?? []).map(({ id, name }) => {
          const isIn = isInGroup(panels, id, thread)
          return <MenuItem key={id} icon="group" label={name} value={isIn ? 'Added' : undefined} off={off || isIn} onPress={() => add(id)} />
        })}
        <MenuItem icon="plus" label="New group" off={off} onPress={() => onNew(thread)} />
      </ScrollView>
      {problem !== null && (
        <Text size="secondary" tone={gone || away ? 'warn' : 'danger'} accessibilityLiveRegion="polite" selectable>
          {problem}
        </Text>
      )}
    </Sheet>
  )
}

interface ServerLinkProps extends MenuProps {
  /** As it was when it was chosen. */
  server: ServerShare
  onBack: () => void
}

/** A server's links, to open, copy and stop, or the buttons that share it. */
function ServerLink({ runtime, host, session, gone, server: chosen, onBack }: ServerLinkProps) {
  const state = useHostState(runtime)
  const shares = useShares(runtime)
  const { list } = useStore(runtime.sessions)
  const [asking, setAsking] = useState(false)
  const [refusal, setRefusal] = useState<string | null>(null)
  const { port } = chosen
  const now = serversOf(shares, list, session.id).find((each) => each.port === port && each.session === chosen.session)
  const { address, phase, public: link } = now ?? chosen
  const away = state && whyAway(state, host)
  const ended = gone || (shares !== null && !now)
  const off = asking || ended || away !== null
  const problem = ended ? 'This server has ended.' : (away ?? refusal)
  const publishing = link?.phase === 'starting'
  const share = (on: boolean, isPublic: boolean) => {
    setAsking(true)
    setRefusal(null)
    runtime
      .request('shares:ask', { session: chosen.session, port, share: on, public: isPublic })
      .catch((error: unknown) => setRefusal(whyFailed(error, host)))
      .finally(() => setAsking(false))
  }
  return (
    <Sheet title={`Port ${port}`} detail={address === null ? wordOf(now ?? chosen) : 'Shared on your tailnet'} onBack={onBack}>
      {address !== null && <SharedAt address={address} ended={ended} off={off} onStop={() => share(false, false)} />}
      {link?.address && (
        <>
          <Text size="secondary" tone="warn">
            Public: anyone with the link can open it
          </Text>
          <SharedAt address={link.address} settling={link.settling} ended={ended} off={off} onStop={() => share(false, true)} />
        </>
      )}
      {link && !link.address && (
        <Text size="secondary" tone="fgMuted" accessibilityLiveRegion="polite" selectable>
          {link.problem ?? `Public link: ${SHARE_WORDS[link.phase]}`}
        </Text>
      )}
      {problem !== null && (
        <Text size="secondary" tone={ended || away ? 'warn' : 'danger'} accessibilityLiveRegion="polite" selectable>
          {problem}
        </Text>
      )}
      <Buttons>
        {address === null && (
          <Button
            kind="primary"
            label={phase === 'starting' ? 'Sharing…' : 'Share'}
            disabled={off || phase === 'starting'}
            onPress={() => share(true, false)}
          />
        )}
        {link !== undefined && !link?.address && !publishing && (
          <Button label="Share publicly" disabled={off} onPress={() => share(true, true)} />
        )}
        {link?.allowAt && <Button label="Allow in Tailscale" onPress={() => open(link.allowAt)} />}
        {publishing && <Button kind="quiet" label="Stop sharing publicly" disabled={ended || away !== null} onPress={() => share(false, true)} />}
      </Buttons>
    </Sheet>
  )
}

const open = (address: string | null) => {
  if (address) void Linking.openURL(address).catch(() => {})
}

interface SharedAtProps {
  address: string
  /** Whether it is so new that it may not open yet. */
  settling?: boolean
  ended: boolean
  off: boolean
  onStop: () => void
}

/** One link of a server that is up. */
function SharedAt({ address, settling = false, ended, off, onStop }: SharedAtProps) {
  const { copied, copy } = useCopy(address)
  return (
    <>
      <Text mono size="secondary" selectable>
        {address}
      </Text>
      {settling && (
        <Text size="small" tone="fgMuted">
          Can take a minute to open the first time
        </Text>
      )}
      <Buttons>
        <Button label="Open link" disabled={ended} onPress={() => open(address)} />
        <Button label={copied ? 'Copied' : 'Copy link'} disabled={ended} onPress={copy} />
        <Button kind="quiet" label="Stop sharing" disabled={off} onPress={onStop} />
      </Buttons>
    </>
  )
}

interface SessionLevelProps extends MenuProps {
  onBack: () => void
  onChosen: () => void
}

/** How much of the session the user's phones are told. */
function SessionLevel({ runtime, host, session, gone, onBack, onChosen }: SessionLevelProps) {
  const state = useHostState(runtime)
  const [saving, setSaving] = useState(false)
  const [refusal, setRefusal] = useState<string | null>(null)
  const away = state && whyAway(state, host)
  const { notify } = session
  const problem = gone ? 'This session has ended.' : (away ?? refusal)
  if (!notify) return null
  const choose = (level: NotifyLevel) => {
    // The default's row has it follow the default again, whatever that comes to be.
    const next = level === notify.defaultLevel ? null : level
    if (next === null ? notify.isDefault : !notify.isDefault && level === notify.level) return onChosen()
    setSaving(true)
    setRefusal(null)
    runtime.setNotify(session.id, next).then(onChosen, (error: unknown) => {
      setSaving(false)
      setRefusal(whyFailed(error, host))
    })
  }
  return (
    <Sheet title="Notifications" detail="For this session, on all your phones" onBack={onBack}>
      <Options
        options={levelsOf(notify.defaultLevel, saving || gone || away !== null)}
        chosen={notify.level}
        onChoose={choose}
      />
      {problem !== null && (
        <Text size="secondary" tone={gone || away ? 'warn' : 'danger'} accessibilityLiveRegion="polite" selectable>
          {problem}
        </Text>
      )}
    </Sheet>
  )
}

interface RenameSessionProps extends MenuProps {
  onCancel: () => void
  onRenamed: () => void
}

/** Asks for a session's name. An empty one gives it its own title back, which the empty field shows. */
function RenameSession({ runtime, host, session, gone, onCancel, onRenamed }: RenameSessionProps) {
  const state = useHostState(runtime)
  const [name, setName] = useState(calledOf(session))
  const [saving, setSaving] = useState(false)
  const [refusal, setRefusal] = useState<string | null>(null)
  const away = state && whyAway(state, host)
  const off = saving || gone || away !== null
  const save = () => {
    if (off) return
    if (name.trim() === calledOf(session)) return onRenamed()
    setSaving(true)
    setRefusal(null)
    runtime.rename(session.id, name).then(onRenamed, (error: unknown) => {
      setSaving(false)
      setRefusal(whyFailed(error, host))
    })
  }
  const problem = gone ? 'This session has ended.' : (away ?? refusal)
  return (
    <Sheet title="Rename session">
      <Field
        label="Name"
        value={name}
        placeholder={session.ownTitle}
        onChangeText={setName}
        // The sheet is already up. Focused on its layout, the field may not be in the window yet, and no keyboard comes.
        autoFocus
        selectTextOnFocus
        returnKeyType="done"
        submitBehavior="submit"
        onSubmitEditing={save}
      />
      {problem !== null && (
        <Text size="secondary" tone={gone || away ? 'warn' : 'danger'} accessibilityLiveRegion="polite" selectable>
          {problem}
        </Text>
      )}
      <Buttons>
        <Button kind="primary" label={saving ? 'Saving…' : 'Save'} disabled={off} onPress={save} />
        <Button kind="quiet" label="Cancel" onPress={onCancel} />
      </Buttons>
    </Sheet>
  )
}

interface EndSessionProps extends MenuProps {
  onCancel: () => void
  onEnded: () => void
}

/** Asks before a session ends, naming those that end with it. */
function EndSession({ runtime, host, session, gone, onCancel, onEnded }: EndSessionProps) {
  const styles = useStyles()
  const { height } = useWindowDimensions()
  const { list } = useStore(runtime.sessions)
  const state = useHostState(runtime)
  // While it ends, what was asked stays as it was.
  const [ending, setEnding] = useState<Ending | null>(null)
  const [refusal, setRefusal] = useState<string | null>(null)
  const { ends, outlives } = ending ?? endingOf(list, session.id)
  const away = state && whyAway(state, host)
  if (gone && ending === null) {
    return (
      <Sheet title={`“${calledOf(session)}” has ended`}>
        <Buttons>
          <Button label="Close" onPress={onCancel} />
        </Buttons>
      </Sheet>
    )
  }
  const end = () => {
    setEnding({ ends, outlives })
    setRefusal(null)
    runtime.request('session:close', { id: session.id, force: true }).then(onEnded, (error: unknown) => {
      setEnding(null)
      setRefusal(whyFailed(error, host))
    })
  }
  const problem = away ?? refusal
  return (
    <Sheet title={`End “${calledOf(session)}”?`}>
      {ends.length > 0 && (
        <>
          <Text size="secondary" tone="fgMuted">
            {ends.length === 1 ? 'This ends with it:' : 'These end with it:'}
          </Text>
          <ScrollView nestedScrollEnabled style={{ maxHeight: height * 0.4 }} contentContainerStyle={styles.ends}>
            {ends.map((each) => (
              <Ends key={each.id} session={each} />
            ))}
          </ScrollView>
        </>
      )}
      {outlives.length > 0 && (
        <Text size="secondary" tone="fgMuted">
          {`${listed(outlives.map(({ name }) => name))} will keep running.`}
        </Text>
      )}
      {problem !== null && (
        <Text size="secondary" tone={away ? 'warn' : 'danger'} accessibilityLiveRegion="polite" selectable>
          {problem}
        </Text>
      )}
      <Buttons>
        <Button
          kind="danger"
          label={ending ? 'Ending…' : ends.length === 0 ? 'End session' : `End ${ends.length + 1} sessions`}
          disabled={ending !== null || away !== null}
          onPress={end}
        />
        <Button kind="quiet" label="Cancel" onPress={onCancel} />
      </Buttons>
    </Sheet>
  )
}

function Ends({ session }: { session: HostSession }) {
  const styles = useStyles()
  const isCommand = session.command !== null
  const tone = STATE_TONES[session.state]
  return (
    <View style={styles.ending}>
      {isCommand ? <Icon name="terminal" size={18} tone={glyphTone(session.state)} /> : <BackendMark backend={session.backend} size={18} />}
      <Text mono={isCommand} numberOfLines={1} style={styles.name}>
        {session.name}
      </Text>
      {tone && (
        <Text size="small" tone={tone}>
          {STATE_WORDS[session.state]}
        </Text>
      )}
    </View>
  )
}

const useStyles = makeStyles(() => ({
  ends: { paddingVertical: space.xs },
  ending: { minHeight: control.touch, flexDirection: 'row', alignItems: 'center', gap: control.leadGap },
  name: { flex: 1, minWidth: 0 }
}))
