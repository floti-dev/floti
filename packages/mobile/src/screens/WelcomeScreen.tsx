import { ScrollView } from 'react-native'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { Button } from '../components/Button'
import { FlotiMark } from '../components/Icon'
import { Foot } from '../components/Page'
import { Text } from '../components/Text'
import { makeStyles, space } from '../theme'
import { useAppNavigation } from '../navigation/types'

/** The first thing the app shows, and what it shows with no hosts. */
export function WelcomeScreen() {
  const styles = useStyles()
  const navigation = useAppNavigation()
  const { top } = useSafeAreaInsets()
  return (
    <>
      <ScrollView style={styles.page} contentContainerStyle={[styles.hero, { paddingTop: top }]}>
        <FlotiMark size={104} />
        <Text size="hero" accessibilityRole="header">
          Floti
        </Text>
      </ScrollView>
      <Foot>
        <Button kind="primary" icon="plus" label="Add a host" onPress={() => navigation.navigate('AddHost')} />
      </Foot>
    </>
  )
}

const useStyles = makeStyles(() => ({
  page: { flex: 1 },
  hero: { flexGrow: 1, alignItems: 'center', justifyContent: 'center', gap: space.xl }
}))
