import { Button } from '../components/Button'
import { useAppNavigation } from '../navigation/types'

/** The home's one action, at the right of the tabs. */
export function NewSessionButton() {
  const navigation = useAppNavigation()
  return <Button icon="plus" label="New session" onPress={() => navigation.navigate('NewSession')} />
}
