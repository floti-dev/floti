import { Icon, type IconName } from '../../components/Icon'
import { Text } from '../../components/Text'
import type { Tone } from '../../theme'

/** How far a key's letters follow the phone's text size: it is no wider for them. */
const LARGEST = 1.2

/** What is drawn on a key: a glyph, a letter or a word. */
export function KeyFace({ label, icon, tone }: { label: string; icon?: IconName | undefined; tone: Tone }) {
  if (icon) return <Icon name={icon} size={icon === 'enter' ? 22 : 20} tone={tone} />
  return (
    <Text size={label.length === 1 ? 'key' : 'word'} tone={tone} numberOfLines={1} maxFontSizeMultiplier={LARGEST}>
      {label}
    </Text>
  )
}
