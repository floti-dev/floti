import { Text as NativeText, type TextProps as NativeTextProps } from 'react-native'
import { type Colors, MONO, type TypeSize, type, useTheme } from '../theme'

export interface TextProps extends NativeTextProps {
  size?: TypeSize
  /** A colour role of the theme. */
  tone?: keyof Colors
  /** For machine data: a path, a branch, a key, a command. */
  mono?: boolean
}

/** Text in the phone's type and the theme's colours. */
export function Text({ size = 'body', tone = 'fg', mono = false, style, ...rest }: TextProps) {
  const { colors } = useTheme()
  return <NativeText style={[type[size], { color: colors[tone] }, mono && { fontFamily: MONO }, style]} {...rest} />
}
