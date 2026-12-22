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
        <Text size="hero" accessibilityRole="header">
          Floti
        </Text>
      </View>
      <Button kind="primary" icon="plus" label="Add a host" onPress={() => navigation.navigate('AddHost')} />
    </ScrollView>
  )
}

const useStyles = makeStyles(() => ({
  page: { flexGrow: 1, paddingHorizontal: space.xxl, gap: space.xxl },
  hero: { flex: 1, alignItems: 'center', justifyContent: 'center', gap: space.xl }
}))
