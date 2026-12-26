import { Text as NativeText, type TextProps as NativeTextProps } from 'react-native'
import { MONO, type Tone, type TypeSize, type, useTheme } from '../theme'

export interface TextProps extends NativeTextProps {
  size?: TypeSize
  /** A colour role of the theme, or a share of its text's. */
  tone?: Tone
  /** For machine data: a path, a branch, a key, a command. */
  mono?: boolean
}

/** Text in the phone's type and the theme's colours. */
export function Text({ size = 'body', tone = 'fg', mono = false, style, ...rest }: TextProps) {
  const { tones } = useTheme()
  return (
    <NativeText
      style={[type[size], { color: tones[tone] }, mono && { fontFamily: MONO }, style]}
      // Android evens out the lines of a text, which breaks a path or a key long before the edge.
      textBreakStrategy={mono ? 'simple' : undefined}
      {...rest}
    />
  )
}
