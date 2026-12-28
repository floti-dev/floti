import { useState } from 'react'
import { FlatList, Pressable, ScrollView, useWindowDimensions, View } from 'react-native'
import { useKeyboardState } from 'react-native-keyboard-controller'
import { Facts } from '../components/Facts'
import { BackendMark, Icon } from '../components/Icon'
import { Search } from '../components/Search'
import { Text } from '../components/Text'
import { control, makeStyles, space } from '../theme'
import { type Choices, type Folder, sameCase, searchFolders, shortPath } from './choices'

export interface Option<T> {
  readonly value: T
  readonly name: string
  readonly detail?: string
  /** In its place, what is known of it, a fact each. */
  readonly facts?: readonly (string | null)[]
  /** The program whose mark stands before it. */
  readonly backend?: string
  /** It cannot be chosen, for the reason in `detail`. */
  readonly off?: boolean
}

interface OptionsProps<T> {
  options: readonly Option<T>[]
  chosen: T
  onChoose: (value: T) => void
}

/** Everything one choice can be, the chosen one checked. */
export function Options<T extends string | number | null>({ options, chosen, onChoose }: OptionsProps<T>) {
  const styles = useStyles()
  const { height } = useWindowDimensions()
  return (
    <ScrollView nestedScrollEnabled style={[styles.options, { maxHeight: height * 0.6 }]} contentContainerStyle={styles.list}>
      {options.map(({ value, name, detail, facts, backend, off = false }) => (
        <OptionRow
          key={String(value)}
          name={name}
          detail={detail}
          facts={facts}
          backend={backend}
          off={off}
          chosen={value === chosen}
          onPress={() => onChoose(value)}
        />
      ))}
    </ScrollView>
  )
}

interface OptionRowProps {
  name: string
  detail?: string | undefined
  facts?: readonly (string | null)[] | undefined
  mono?: boolean
  backend?: string | undefined
  off?: boolean
  chosen: boolean
  onPress: () => void
}

function OptionRow({ name, detail, facts, mono = false, backend, off = false, chosen, onPress }: OptionRowProps) {
  const styles = useStyles()
  return (
    <Pressable
      accessibilityRole="radio"
      accessibilityState={{ checked: chosen, disabled: off }}
      disabled={off}
      onPress={onPress}
      style={({ pressed }) => [styles.option, pressed && styles.pressed]}
    >
      {backend !== undefined && (
        <View style={styles.lead}>
          <BackendMark backend={backend} size={18} {...(off && { tone: 'off' })} />
        </View>
      )}
      <View style={styles.text}>
        <Text tone={off ? 'off' : 'fg'} numberOfLines={1}>
          {name}
        </Text>
        {detail !== undefined && detail !== '' && (
          <Text size="small" tone={off ? 'off' : 'fgMuted'} mono={mono} numberOfLines={mono ? 1 : 2} ellipsizeMode={mono ? 'middle' : 'tail'}>
            {detail}
          </Text>
        )}
        {facts !== undefined && <Facts size="small" facts={facts} />}
      </View>
      {chosen && <Icon name="check" size={18} tone={off ? 'off' : 'accent'} />}
    </Pressable>
  )
}

interface FoldersProps {
  choices: Choices
  chosen: Folder | null
  onChoose: (folder: Folder) => void
}

/** What of the screen is over and under the folders in their sheet. */
const AROUND = 170

/** The host's projects to search, and any other folder by its whole path. */
export function Folders({ choices, chosen, onChoose }: FoldersProps) {
  const styles = useStyles()
  const { height } = useWindowDimensions()
  const keyboard = useKeyboardState((state) => (state.isVisible ? state.height : 0))
  const [typed, setTyped] = useState('')
  const found = searchFolders(choices, typed)
  return (
    <View style={[styles.folders, { height: Math.min(height * 0.6, height - keyboard - AROUND) }]}>
      <Search
        mono
        label="Search projects or type a path"
        placeholder="Search or type a path"
        value={typed}
        onChange={setTyped}
      />
      <FlatList
        data={found}
        keyExtractor={({ path }) => path}
        keyboardShouldPersistTaps="handled"
        nestedScrollEnabled
        style={styles.found}
        contentContainerStyle={styles.list}
        ListEmptyComponent={
          <Text size="secondary" tone="fgSubtle" style={styles.none}>
            {typed.trim() === '' ? 'No projects found.' : 'No match.'}
          </Text>
        }
        renderItem={({ item }) => (
          <OptionRow
            name={item.isProject ? item.name : 'Use this folder'}
            detail={shortPath(item.path, choices.home)}
            mono
            chosen={chosen !== null && sameCase(item.path) === sameCase(chosen.path)}
            onPress={() => onChoose(item)}
          />
        )}
      />
    </View>
  )
}

const useStyles = makeStyles(({ fills }) => ({
  // The rows run from edge to edge of the sheet they are in.
  options: { marginHorizontal: -space.xl },
  list: { paddingBottom: space.xs },
  option: {
    minHeight: control.row,
    flexDirection: 'row',
    alignItems: 'center',
    gap: control.leadGap,
    paddingHorizontal: space.xl,
    paddingVertical: space.sm
  },
  pressed: { backgroundColor: fills.plain },
  lead: { width: control.lead, alignItems: 'center' },
  text: { flex: 1, minWidth: 0 },
  folders: { gap: space.sm },
  found: { flex: 1, marginHorizontal: -space.xl },
  none: { paddingVertical: space.md, paddingHorizontal: space.xl }
}))
