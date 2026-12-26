import { useState } from 'react'
import type { HostSettingsPatch } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Button, Buttons } from '../components/Button'
import { Island } from '../components/Island'
import { Sheet } from '../components/Sheet'
import { Text } from '../components/Text'
import { Toggle } from '../components/Toggle'
import { useHost, useHostDetails, useHostState } from '../hosts'
import { Options } from '../launch/Options'
import { whyAway, whyFailed } from '../launch/reasons'
import type { PageProps } from '../navigation/types'
import { levelsOf } from '../notify/levels'
import { useHostLevels } from '../notify/useHostLevels'

/** What one computer tells the user's phones where they chose nothing else. */
export function HostLevelsSheet({ navigation, route }: PageProps<'HostLevels'>) {
  const runtime = useHost(route.params.hostId)
  const host = useHostDetails(runtime)
  const state = useHostState(runtime)
  const levels = useHostLevels(runtime)
  const [saving, setSaving] = useState(false)
  const [refusal, setRefusal] = useState<string | null>(null)
  if (!runtime || !host || !state) {
    return (
      <Sheet title="This computer was removed">
        <Buttons>
          <Button label="Close" onPress={() => navigation.goBack()} />
        </Buttons>
      </Sheet>
    )
  }
  const away = whyAway(state, host)
  const off = saving || away !== null || levels === null
  const write = (patch: HostSettingsPatch) => {
    setSaving(true)
    setRefusal(null)
    runtime
      .request('settings:write', patch)
      .catch((error: unknown) => setRefusal(whyFailed(error, host)))
      .finally(() => setSaving(false))
  }
  const problem = away ?? refusal
  return (
    <Sheet title={`Notifications from ${host.name}`} detail="For sessions without their own choice">
      <Options
        options={levelsOf(null, off)}
        chosen={levels?.level ?? null}
        onChoose={(notifyDefault) => notifyDefault !== null && notifyDefault !== levels?.level && write({ notifyDefault })}
      />
      <Text size="small" tone="fgMuted">
        Agents tell you when they finish only if set to Every response.
      </Text>
      <Island>
        <Toggle
          label="Notify my phone while I use a computer"
          on={levels?.fromComputer ?? false}
          disabled={off}
          onChange={(notifyFromComputer) => write({ notifyFromComputer })}
        />
      </Island>
      {problem !== null && (
        <Text size="secondary" tone={away ? 'warn' : 'danger'} accessibilityLiveRegion="polite" selectable>
          {problem}
        </Text>
      )}
    </Sheet>
  )
}
