import { Linking, View } from 'react-native'
import { Button } from '../components/Button'
import { Empty } from '../components/Empty'
import { PageHeader } from '../components/PageHeader'
import type { HostRuntime } from '../runtime/types'
import { makeStyles } from '../theme'
import type { GoTo } from './goTo'
import { Pinned } from './Pager'
import { type LinkPanel, nameOf, type Panel, placeOf } from './panels'
import { StripFoot } from './Strip'

interface LinkPageProps {
  runtime: HostRuntime
  panel: LinkPanel
  panels: readonly Panel[]
  goTo: GoTo
  /** Whether the user is looking at it, with no page over it. */
  showing: boolean
}

/** A web page of the computer's own that is shared, which opens in the phone's browser. */
export function LinkPage({ runtime, panel, panels, goTo, showing }: LinkPageProps) {
  const styles = useStyles()
  return (
    <>
      <Pinned style={styles.head}>
        <PageHeader title={nameOf(panel)} detail={placeOf(panel)} />
      </Pinned>
      <View style={styles.body}>
        <Empty
          title={nameOf(panel)}
          detail={panel.link}
          action={<Button kind="primary" icon="external" label="Open" onPress={() => void Linking.openURL(panel.link).catch(() => {})} />}
        />
      </View>
      <StripFoot strip={{ host: runtime, panels, on: panel.key, tasks: [], goTo }} showing={showing} />
    </>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  // The line between two pages ends under it.
  head: { backgroundColor: colors.bg },
  body: { flex: 1, backgroundColor: colors.bg }
}))
