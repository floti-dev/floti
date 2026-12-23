import { useEffect, useState } from 'react'
import { Image, PixelRatio, View } from 'react-native'
import { pluginPages } from '../../modules/plugin-page/src'
import { Icon } from '../components/Icon'
import { makeStyles, radius, useTheme } from '../theme'

/** Each icon as it was drawn, by its address and size. */
const drawn = new Map<string, Promise<string | null>>()

function draw(icon: string, side: number): Promise<string | null> {
  const key = `${side} ${icon}`
  let drawing = drawn.get(key)
  if (!drawing) drawn.set(key, (drawing = pluginPages.glyph(icon, side).catch(() => null)))
  return drawing
}

/** A plugin's icon in the theme's colour, on the square a row begins with. A plug stands for one that cannot be drawn. */
export function PluginIcon({ icon }: { icon: string | null }) {
  const styles = useStyles()
  const { colors } = useTheme()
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
    <View style={styles.lead}>
      {uri !== null ? (
        <Image source={{ uri }} style={{ width: SIDE, height: SIDE, tintColor: colors.fgMuted }} />
      ) : (
        known && <Icon name="plug" size={SIDE} tone="fgMuted" />
      )}
    </View>
  )
}

const SIDE = 18

const useStyles = makeStyles(({ colors }) => ({
  lead: {
    width: 34,
    height: 34,
    alignItems: 'center',
    justifyContent: 'center',
    borderRadius: radius.island,
    backgroundColor: colors.surfaceRaised
  }
}))
