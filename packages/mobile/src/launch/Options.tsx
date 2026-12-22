import { useState } from 'react'
import { FlatList, Pressable, ScrollView, TextInput, useWindowDimensions, View } from 'react-native'
import { useKeyboardState } from 'react-native-keyboard-controller'
import { BackendMark, Icon } from '../components/Icon'
import { Text } from '../components/Text'
import { makeStyles, MONO, radius, space, TOUCH, type } from '../theme'
import { type Choices, type Folder, sameCase, searchFolders, shortPath } from './choices'

export interface Option<T> {
  readonly value: T
  readonly name: string
  readonly detail?: string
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
    <ScrollView nestedScrollEnabled style={{ maxHeight: height * 0.6 }} contentContainerStyle={styles.list}>
      {options.map(({ value, name, detail, backend, off = false }) => (
        <OptionRow
          key={String(value)}
          name={name}
          detail={detail}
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
  mono?: boolean
  backend?: string | undefined
  off?: boolean
  chosen: boolean
  onPress: () => void
}

function OptionRow({ name, detail, mono = false, backend, off = false, chosen, onPress }: OptionRowProps) {
  const styles = useStyles()
  return (
    <Pressable
      accessibilityRole="radio"
      accessibilityState={{ checked: chosen, disabled: off }}
      disabled={off}
      onPress={onPress}
      style={({ pressed }) => [styles.option, off && styles.off, pressed && styles.pressed]}
    >
      {backend !== undefined && <BackendMark backend={backend} />}
      <View style={styles.text}>
        <Text numberOfLines={1}>{name}</Text>
        {detail !== undefined && detail !== '' && (
          <Text size="small" tone="fgSubtle" mono={mono} numberOfLines={mono ? 1 : 2} ellipsizeMode={mono ? 'middle' : 'tail'}>
            {detail}
          </Text>
        )}
      </View>
      {chosen && <Icon name="check" size={18} tone="accentText" />}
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
      <TextInput
        accessibilityLabel="Search projects or type a path"
        placeholder="Search or type a path"
        placeholderTextColor={styles.placeholder.color}
        value={typed}
        onChangeText={setTyped}
        autoCapitalize="none"
        autoCorrect={false}
        style={styles.search}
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

const useStyles = makeStyles(({ colors }) => ({
  list: { paddingBottom: space.xs },
  option: {
    minHeight: TOUCH,
    flexDirection: 'row',
    alignItems: 'center',
    gap: space.md,
    paddingHorizontal: space.md,
    paddingVertical: space.sm,
    borderRadius: radius.island,
    overflow: 'hidden'
  },
  off: { opacity: 0.5 },
  pressed: { backgroundColor: colors.hover },
  text: { flex: 1, minWidth: 0 },
  folders: { gap: space.sm },
  search: {
    minHeight: TOUCH,
    paddingHorizontal: 14,
    borderWidth: 1,
    borderColor: colors.border,
    borderRadius: radius.well,
    backgroundColor: colors.surfaceSunken,
    color: colors.fg,
    fontFamily: MONO,
    fontSize: type.body.fontSize
  },
  placeholder: { color: colors.fgSubtle },
  found: { flex: 1 },
  none: { padding: space.md }
}))
