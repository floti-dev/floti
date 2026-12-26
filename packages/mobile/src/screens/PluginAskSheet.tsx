import { useEffect, useState } from 'react'
import { ScrollView, useWindowDimensions, View } from 'react-native'
import type { SecretsState } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Button, Buttons } from '../components/Button'
import { Fact, Island } from '../components/Island'
import { PasswordField } from '../components/PasswordField'
import { Sheet } from '../components/Sheet'
import { Text } from '../components/Text'
import { useHostDetails, useStore } from '../hosts'
import { gridFor } from '../launch/draft'
import { whyFailed, whyNotStarted } from '../launch/reasons'
import type { PageProps } from '../navigation/types'
import { useHostPlugins } from '../plugins'
import { PluginIcon } from '../plugins/PluginIcon'
import type { Ask, HostPlugins } from '../plugins/plugins'
import { SETTLES_MS } from '../plugins/taps'
import type { Host } from '../runtime/types'
import { clock } from '../session/clock'
import { makeStyles, radius, space } from '../theme'

/**
 * What a plugin's page asks the user for, in the app's own words. What is the
 * plugin's is shown as its host gave it, and closing the sheet is a no.
 */
export function PluginAskSheet({ navigation, route }: PageProps<'PluginAsk'>) {
  const { hostId, requestId } = route.params
  const plugins = useHostPlugins(hostId)
  const host = useHostDetails(plugins?.host ?? null)
  const [ask] = useState(() => plugins?.asks.get().find((each) => each.requestId === requestId) ?? null)
  const close = () => {
    if (navigation.isFocused()) navigation.goBack()
  }
  if (!plugins || !host || !ask) {
    return (
      <Sheet title="The page no longer asks for this">
        <Buttons>
          <Button label="Close" onPress={close} />
        </Buttons>
      </Sheet>
    )
  }
  const asked = { plugins, host, onClose: close }
  if (ask.kind === 'secret') return <Secret ask={ask} {...asked} />
  return (
    <Start
      ask={ask}
      {...asked}
      onStarted={(sessionId) => {
        if (navigation.isFocused()) navigation.replace('Session', { hostId, sessionId })
      }}
    />
  )
}

interface AskedProps<Kind extends Ask['kind']> {
  ask: Extract<Ask, { kind: Kind }>
  plugins: HostPlugins
  host: Host
  onClose: () => void
}

/** Closes the sheet over an ask that its page, or its host, took back. */
function useTakenBack({ ask, plugins, onClose }: AskedProps<'session'> | AskedProps<'secret'>, answering: boolean) {
  const there = useStore(plugins.asks).some(({ requestId }) => requestId === ask.requestId)
  useEffect(() => {
    if (!there && !answering) onClose()
    // Closed once, as the ask goes.
  }, [there, answering])
}

/** Whether the sheet has been up for long enough that a press on it was meant for it. */
function useSettled(): () => boolean {
  const [since] = useState(clock.now)
  return () => clock.now() - since >= SETTLES_MS
}

function Start(props: AskedProps<'session'> & { onStarted: (sessionId: number) => void }) {
  const { ask, plugins, host, onClose, onStarted } = props
  const styles = useStyles()
  const { width, height } = useWindowDimensions()
  const [plugin] = useState(() => plugins.get(ask.plugin))
  const [starting, setStarting] = useState(false)
  const [refusal, setRefusal] = useState<string | null>(null)
  useTakenBack(props, starting || refusal !== null)
  useEffect(() => () => plugins.sessionRefused(ask.requestId), [plugins, ask])
  const settled = useSettled()
  const start = () => {
    if (!settled()) return
    setStarting(true)
    plugins.startSession(ask.requestId, gridFor(width, height)).then(
      (id) => (id === null ? onClose() : onStarted(id)),
      (error: unknown) => {
        setStarting(false)
        setRefusal(whyNotStarted(error, host))
      }
    )
  }
  return (
    <Sheet title={`${plugin?.name ?? ask.plugin} asks to start a session`} mark={<PluginIcon icon={plugin?.icon ?? null} />}>
      <Island>
        {ask.name !== '' && <Fact label="Name" value={ask.name} />}
        <Fact label="Host" value={host.name} />
        <Fact label="Folder" value={ask.cwd} />
        <Fact label="Program" value={ask.backendName ?? 'Claude Code'} />
      </Island>
      {ask.prompt !== '' && (
        <View style={styles.message}>
          <Text size="label" tone="fgMuted">
            First message
          </Text>
          <ScrollView nestedScrollEnabled style={[styles.said, { maxHeight: height * 0.3 }]}>
            <Text size="secondary" selectable style={styles.words}>
              {ask.prompt}
            </Text>
          </ScrollView>
        </View>
      )}
      {refusal !== null && (
        <Text size="secondary" tone="danger" accessibilityLiveRegion="polite" selectable>
          {refusal}
        </Text>
      )}
      {refusal === null ? (
        <Buttons>
          <Button kind="primary" label={starting ? 'Starting…' : 'Start session'} disabled={starting} onPress={start} />
          <Button kind="quiet" label="Cancel" onPress={onClose} />
        </Buttons>
      ) : (
        <Buttons>
          <Button label="Close" onPress={onClose} />
        </Buttons>
      )}
    </Sheet>
  )
}

/** Takes a secret and gives it to the host. It is kept in this sheet alone, which goes as soon as it is saved. */
function Secret(props: AskedProps<'secret'>) {
  const { ask, plugins, host, onClose } = props
  const [plugin] = useState(() => plugins.get(ask.plugin))
  const [value, setValue] = useState('')
  const [saving, setSaving] = useState(false)
  const [refusal, setRefusal] = useState<string | null>(null)
  const { state, failure } = useSecrets(plugins, host)
  useTakenBack(props, saving)
  // However the sheet goes, but for a value that was saved, it is a no.
  useEffect(() => () => plugins.secretRefused(ask.requestId), [plugins, ask])
  const stored = state?.secrets.find(({ key }) => key === ask.key)
  const name = plugin?.name ?? ask.plugin
  const off = saving || state?.available !== true || (value === '' && !stored)
  const settled = useSettled()
  const save = () => {
    if (off || !settled()) return
    setSaving(true)
    setRefusal(null)
    const secret = {
      key: ask.key,
      value: value === '' ? null : value,
      hosts: [...new Set([...(stored?.hosts ?? []), ...ask.hosts])],
      plugins: [...new Set([...(stored?.plugins ?? []), ask.plugin])]
    }
    const saved = () => {
      plugins.secretSaved(ask.requestId)
      onClose()
    }
    plugins.host.request('secrets:save', secret).then(saved, (error: unknown) => {
      setSaving(false)
      setRefusal(whyFailed(error, host))
    })
  }
  const problem =
    refusal ?? failure ?? (state?.available === false ? `${host.name} cannot encrypt, so Floti stores no secrets there.` : null)
  return (
    <Sheet title={`${name} needs a secret`} mark={<PluginIcon icon={plugin?.icon ?? null} />}>
      <Island>
        <Fact label="Host" value={host.name} />
        <Fact label="Key" value={ask.key} />
        {ask.hosts.map((address, index) => (
          <Fact key={address} label={index === 0 ? 'Sent to' : ''} value={address} />
        ))}
      </Island>
      <PasswordField
        label="Value"
        what="value"
        {...(stored && { placeholder: 'Leave empty to keep the saved one' })}
        value={value}
        onChange={setValue}
        onSubmit={save}
      />
      <Text size="small" tone="fgMuted">
        {`Stored encrypted on ${host.name}. ${name} can use it in requests to these addresses and in programs it runs.`}
      </Text>
      {problem !== null && (
        <Text size="secondary" tone="danger" accessibilityLiveRegion="polite" selectable>
          {problem}
        </Text>
      )}
      <Buttons>
        <Button kind="primary" label={saving ? 'Saving…' : 'Save'} disabled={off} onPress={save} />
        <Button kind="quiet" label="Cancel" onPress={onClose} />
      </Buttons>
    </Sheet>
  )
}

/** The names of the host's secrets and who may use each, so that saving one takes nothing from another plugin. */
function useSecrets(plugins: HostPlugins, host: Host): { state: SecretsState | null; failure: string | null } {
  const [state, setState] = useState<SecretsState | null>(null)
  const [failure, setFailure] = useState<string | null>(null)
  useEffect(() => {
    let shown = true
    plugins.host.request('secrets:list', null).then(
      (now) => {
        if (shown) setState(now)
      },
      (error: unknown) => {
        if (shown) setFailure(whyFailed(error, host))
      }
    )
    return () => {
      shown = false
    }
    // Once, as the sheet opens.
  }, [plugins])
  return { state, failure }
}

const useStyles = makeStyles(({ fills }) => ({
  message: { gap: 7 },
  // As a field stands, for it is what would be typed.
  said: { marginHorizontal: space.lg - space.xl, borderRadius: radius.field, backgroundColor: fills.sunken },
  words: { paddingHorizontal: space.lg, paddingVertical: 14 }
}))
