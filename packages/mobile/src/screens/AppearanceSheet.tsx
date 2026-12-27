import { Pressable, View } from 'react-native'
import { ACCENT_SWATCHES, GREY_MESSAGES } from '../../../core/src/theme/themes'
import { Icon } from '../components/Icon'
import { Section } from '../components/Island'
import { Sheet } from '../components/Sheet'
import { Text } from '../components/Text'
import { useStore } from '../hosts'
import { appearance, chooseAppearance } from '../native/appearance'
import { control, makeStyles, MATCHING, radius, space, type Theme, themeBy, THEMES, TOUCH, useTheme } from '../theme'

/** The theme and the accent the app is drawn in, and what the user's messages stand on. A choice shows at once, so the sheet stays. */
export function AppearanceSheet() {
  const styles = useStyles()
  const { id, name } = useTheme()
  const { theme: chosen, accent, message } = useStore(appearance)
  return (
    <Sheet title="Appearance">
      <View accessibilityRole="radiogroup" style={styles.themes}>
        {[...THEMES.values()].map((theme) => (
          <ThemeRow
            key={theme.id}
            name={theme.name}
            sample={[themeBy(theme.id, accent)]}
            chosen={theme.id === chosen}
            onPress={() => chooseAppearance({ theme: theme.id })}
          />
        ))}
        <ThemeRow
          name="Match phone"
          sample={[themeBy(MATCHING.dark, accent), themeBy(MATCHING.light, accent)]}
          chosen={chosen === null}
          onPress={() => chooseAppearance({ theme: null })}
        />
      </View>
      <Section title="Accent">
        <View accessibilityRole="radiogroup" style={styles.accents}>
          {[{ name: `${name}’s own`, hex: null }, ...ACCENT_SWATCHES].map(({ name: label, hex }) => (
            <Swatch
              key={label}
              label={label}
              color={themeBy(id, hex).colors.accent}
              chosen={hex === accent}
              onPress={() => chooseAppearance({ accent: hex })}
            />
          ))}
        </View>
      </Section>
      <Section title="Your messages">
        <View accessibilityRole="radiogroup" style={styles.accents}>
          {[{ name: `${name}’s own`, hex: null }, { name: 'Grey', hex: GREY_MESSAGES }, ...ACCENT_SWATCHES].map(({ name: label, hex }) => (
            <Swatch
              key={label}
              label={label}
              color={themeBy(id, accent, hex).colors.message}
              chosen={hex === message}
              onPress={() => chooseAppearance({ message: hex })}
            />
          ))}
        </View>
      </Section>
    </Sheet>
  )
}

interface ThemeRowProps {
  name: string
  /** The theme, or the two it is in turn. */
  sample: readonly Theme[]
  chosen: boolean
  onPress: () => void
}

function ThemeRow({ name, sample, chosen, onPress }: ThemeRowProps) {
  const styles = useStyles()
  return (
    <Pressable
      accessibilityRole="radio"
      accessibilityLabel={name}
      accessibilityState={{ checked: chosen }}
      onPress={onPress}
      style={({ pressed }) => [styles.theme, pressed && styles.pressed]}
    >
      <View style={styles.sample}>
        {sample.map(({ id, colors }) => (
          <View key={id} style={[styles.ground, { backgroundColor: colors.bg }]}>
            <Text size="meta" maxFontSizeMultiplier={1} style={{ color: colors.fg }}>
              {sample.length === 1 ? 'Aa' : 'A'}
            </Text>
            {sample.length === 1 && <View style={[styles.dot, { backgroundColor: colors.accent }]} />}
          </View>
        ))}
      </View>
      <Text numberOfLines={1} style={styles.name}>
        {name}
      </Text>
      {chosen && <Icon name="check" size={18} tone="accent" />}
    </Pressable>
  )
}

function Swatch({ label, color, chosen, onPress }: { label: string; color: string; chosen: boolean; onPress: () => void }) {
  const styles = useStyles()
  return (
    <Pressable
      accessibilityRole="radio"
      accessibilityLabel={label}
      accessibilityState={{ checked: chosen }}
      onPress={onPress}
      style={styles.swatch}
    >
      {/* A view of its own for each: Android drops the corners of one that changes. */}
      <View key={String(chosen)} style={[styles.ring, chosen && styles.ringOn]}>
        <View key={color} style={[styles.color, { backgroundColor: color }]} />
      </View>
    </Pressable>
  )
}

const useStyles = makeStyles(({ colors, fills }) => ({
  // The rows run from edge to edge of the sheet they are in.
  themes: { marginHorizontal: -space.xl },
  theme: {
    minHeight: control.row,
    flexDirection: 'row',
    alignItems: 'center',
    gap: space.md,
    paddingHorizontal: space.xl
  },
  pressed: { backgroundColor: fills.plain },
  sample: {
    ...control.sample,
    flexDirection: 'row',
    borderWidth: 1,
    borderColor: colors.borderStrong,
    borderRadius: radius.segment,
    overflow: 'hidden'
  },
  ground: { flex: 1, flexDirection: 'row', alignItems: 'center', justifyContent: 'center', gap: 5 },
  dot: { width: 7, height: 7, borderRadius: radius.pill },
  name: { flex: 1 },
  // The first round stands under the names of the rows, and its room to the touch before them.
  accents: { flexDirection: 'row', flexWrap: 'wrap', marginLeft: (control.swatch.size - TOUCH) / 2 },
  swatch: { width: TOUCH, height: TOUCH, alignItems: 'center', justifyContent: 'center' },
  ring: {
    width: control.swatch.ring,
    height: control.swatch.ring,
    alignItems: 'center',
    justifyContent: 'center',
    borderRadius: radius.pill
  },
  ringOn: { borderWidth: control.line, borderColor: colors.fg },
  color: { width: control.swatch.size, height: control.swatch.size, borderRadius: radius.pill }
}))
