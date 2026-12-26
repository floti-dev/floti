import { useEffect, useState } from 'react'
import { Image, PixelRatio, View } from 'react-native'
import { pluginPages } from '../../modules/plugin-page/src'
import { Icon } from '../components/Icon'
import { control, type Tone, useTheme } from '../theme'

/** Each icon as it was drawn, by its address and size. */
const drawn = new Map<string, Promise<string | null>>()

function draw(icon: string, side: number): Promise<string | null> {
  const key = `${side} ${icon}`
  let drawing = drawn.get(key)
  if (!drawing) drawn.set(key, (drawing = pluginPages.glyph(icon, side).catch(() => null)))
  return drawing
}

/** A plugin's icon in the theme's colour, as wide as the mark a row begins with. A plug stands for one that cannot be drawn. */
export function PluginIcon({ icon, tone = 'fgMuted' }: { icon: string | null; tone?: Tone }) {
  const { tones } = useTheme()
  const [shape, setShape] = useState<{ of: string; uri: string | null } | null>(null)
  useEffect(() => {
    if (icon === null) return
    let shown = true
    void draw(icon, PixelRatio.getPixelSizeForLayoutSize(SIDE)).then((uri) => {
      if (shown) setShape({ of: icon, uri })
    })
    return () => {
      shown = false
    }
  }, [icon])
  const known = icon === null || shape?.of === icon
  const uri = icon !== null && shape?.of === icon ? shape.uri : null
  return (
    <View style={SQUARE}>
      {uri !== null ? (
        <Image source={{ uri }} style={{ width: SIDE, height: SIDE, tintColor: tones[tone] }} />
      ) : (
        known && <Icon name="plug" size={SIDE} tone={tone} />
      )}
    </View>
  )
}

const SIDE = control.lead
const SQUARE = { width: SIDE, height: SIDE }
