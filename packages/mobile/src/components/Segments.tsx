import { Pressable, View } from 'react-native'
import { control, makeStyles, radius, TOUCH } from '../theme'
import { Icon, type IconName } from './Icon'
import { Text } from './Text'

interface SegmentsProps {
  /** What is chosen, for a screen reader. */
  label: string
  /** One with an icon shows that in place of its name. */
  options: readonly { readonly id: string; readonly name: string; readonly icon?: IconName }[]
  chosen: string | null
  disabled?: boolean
  onChoose: (id: string) => void
}

/** A choice of two or three, side by side. Only the chosen one has a fill. */
export function Segments({ label, options, chosen, disabled = false, onChoose }: SegmentsProps) {
  const styles = useStyles()
  return (
    <View style={styles.row} accessibilityRole="radiogroup" accessibilityLabel={label}>
      {options.map(({ id, name, icon }) => {
        const isChosen = id === chosen
        return (
          <Pressable
            key={id}
            accessibilityRole="radio"
            accessibilityLabel={name}
            accessibilityState={{ checked: isChosen, disabled }}
            disabled={disabled}
            onPress={() => onChoose(id)}
            style={[styles.part, icon && styles.glyphPart]}
          >
            {({ pressed }) => {
              const tone = disabled ? 'off' : isChosen ? 'fg' : 'fgMuted'
              const fill = isChosen ? (pressed ? 'chosenPressed' : 'chosen') : pressed ? 'pressed' : 'none'
              return (
                // A view of its own for each fill: Android drops the corners of a ground that changes.
                <View key={fill} style={[styles.fill, icon ? styles.glyph : styles.word, styles[fill]]}>
                  {icon ? (
                    <Icon name={icon} tone={tone} />
                  ) : (
                    <Text size="button" tone={tone} numberOfLines={1}>
                      {name}
                    </Text>
                  )}
                </View>
              )
            }}
          </Pressable>
        )
      })}
    </View>
  )
}

const useStyles = makeStyles(({ fills }) => ({
  row: { flexDirection: 'row' },
  part: { minWidth: TOUCH, height: TOUCH, flexShrink: 1, justifyContent: 'center', alignItems: 'center' },
  glyphPart: { minWidth: control.touch, height: control.touch },
  fill: { height: control.glyph.height, justifyContent: 'center', alignItems: 'center', borderRadius: radius.segment },
  word: { paddingHorizontal: 13 },
  glyph: { width: control.glyph.width },
  none: {},
  pressed: { backgroundColor: fills.plain },
  chosen: { backgroundColor: fills.chosen },
  chosenPressed: { backgroundColor: fills.chosenPressed }
}))
