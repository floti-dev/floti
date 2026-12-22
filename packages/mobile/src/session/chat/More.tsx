import { use } from 'react'
import { Pressable, type ViewStyle } from 'react-native'
import { Text } from '../../components/Text'
import { makeStyles, space } from '../../theme'
import { afterLayout, OpenRowsContext } from './Expandable'

interface MoreProps {
  label: string
  onPress: () => void
  style?: ViewStyle
}

/** Shows the rest of something long, and the chat stays where it is. */
export function More({ label, onPress, style }: MoreProps) {
  const styles = useStyles()
  const { changing, changed } = use(OpenRowsContext)
  const press = () => {
    changing()
    onPress()
    afterLayout(changed)
  }
  return (
    <Pressable accessibilityRole="button" onPress={press} hitSlop={{ top: 8, bottom: 8 }} style={[styles.more, style]}>
      <Text size="small" tone="accentText">
        {label}
      </Text>
    </Pressable>
  )
}

const useStyles = makeStyles(() => ({ more: { alignSelf: 'flex-start', paddingTop: space.xs } }))
