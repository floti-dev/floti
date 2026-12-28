import { type StyleProp, View, type ViewStyle } from 'react-native'
import { makeStyles, type Tone, type TypeSize } from '../theme'
import { Text } from './Text'

interface FactsProps {
  /** One that is not known is null, and left out. */
  facts: readonly (string | null | undefined)[]
  size?: TypeSize
  tone?: Tone
  style?: StyleProp<ViewStyle>
}

/** Facts on one line, apart by the space between them and by nothing else. Where there is no room the longest is cut first. */
export function Facts({ facts, size = 'meta', tone = 'fgMuted', style }: FactsProps) {
  const styles = useStyles()
  return (
    <View style={[styles.facts, style]}>
      {facts.map((fact, index) =>
        fact ? (
          <Text key={index} size={size} tone={tone} numberOfLines={1} style={{ flexShrink: fact.length }}>
            {fact}
          </Text>
        ) : null
      )}
    </View>
  )
}

const useStyles = makeStyles(() => ({
  facts: { flexDirection: 'row', gap: 9, minWidth: 0, flexShrink: 1 }
}))
