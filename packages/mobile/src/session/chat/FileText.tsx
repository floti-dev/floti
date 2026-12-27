import { Text, type TextProps } from '../../components/Text'
import { makeStyles } from '../../theme'
import { useOpenFile } from './folder'

/** Text that names the file at `path`, which a tap opens. With none it is only text. */
export function FileText({ path, style, ...rest }: TextProps & { path: string | null }) {
  const styles = useStyles()
  const open = useOpenFile()(path ?? '')
  if (path === null || !open) return <Text style={style} {...rest} />
  return <Text accessibilityRole="link" onPress={open} style={[style, styles.link]} {...rest} />
}

const useStyles = makeStyles(() => ({ link: { textDecorationLine: 'underline' } }))
