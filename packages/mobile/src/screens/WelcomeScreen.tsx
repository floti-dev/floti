import { ScrollView, View } from 'react-native'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { Button } from '../components/Button'
import { FlotiMark } from '../components/Icon'
import { Text } from '../components/Text'
import { makeStyles, space } from '../theme'
import { useAppNavigation } from '../navigation/types'

/** The first thing the app shows, and what it shows with no hosts. */
export function WelcomeScreen() {
  const styles = useStyles()
  const navigation = useAppNavigation()
  const { top, bottom } = useSafeAreaInsets()
  return (
    <ScrollView contentContainerStyle={[styles.page, { paddingTop: top, paddingBottom: bottom + space.lg }]}>
      <View style={styles.hero}>
        <FlotiMark size={104} />
        <View style={styles.words}>
          <Text size="hero" accessibilityRole="header">
            Floti
          </Text>
          <Text tone="fgMuted" style={styles.centered}>
            Every session on your computers, on this phone.
          </Text>
        </View>
      </View>
      <View style={styles.start}>
        <Text size="small" tone="fgSubtle" style={styles.centered}>
          Floti reaches each computer over SSH, through your own network or VPN.
        </Text>
        <Button kind="primary" icon="plus" label="Add a host" onPress={() => navigation.navigate('AddHost')} />
      </View>
    </ScrollView>
  )
}

const useStyles = makeStyles(() => ({
  page: { flexGrow: 1, paddingHorizontal: space.xxl, gap: space.xxl },
  hero: { flex: 1, alignItems: 'center', justifyContent: 'center', gap: space.xl },
  words: { alignItems: 'center', gap: 10, maxWidth: 280 },
  start: { gap: space.lg },
  centered: { textAlign: 'center' }
}))
