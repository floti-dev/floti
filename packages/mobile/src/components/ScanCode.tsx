import { useAppNavigation } from '../navigation/types'
import { Button } from './Button'

/** Opens the scanner, for a host that lets this phone in only with a new code. */
export function ScanCode() {
  const navigation = useAppNavigation()
  return <Button small label="Scan a new code" onPress={() => navigation.navigate('AddHost')} />
}
