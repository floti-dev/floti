import { useState } from 'react'
import { FlatList, Pressable, ScrollView, SectionList, useWindowDimensions, View } from 'react-native'
import { useKeyboardState } from 'react-native-keyboard-controller'
import { Facts } from '../components/Facts'
import {
  FAVORITES,
  foldGroups,
  type ListedLocal,
  type ListedModels,
  LOCAL_GROUP,
  type ModelChoice,
  modelList,
  modelRows
} from '../../../core/src/models/modelList'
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
  /** A local model's size, set in mono after its detail. */
  size?: string | undefined
  backend?: string | undefined
  off?: boolean
  chosen: boolean
  onPress: () => void
}

function OptionRow({ name, detail, facts, mono = false, size, backend, off = false, chosen, onPress }: OptionRowProps) {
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
          <View style={styles.detail}>
            <Text size="small" tone={off ? 'off' : 'fgMuted'} mono={mono} numberOfLines={mono ? 1 : 2} ellipsizeMode={mono ? 'middle' : 'tail'}>
              {detail}
            </Text>
            {size !== undefined && (
              <Text size="small" tone={off ? 'off' : 'fgMuted'} mono>
                {size}
              </Text>
            )}
          </View>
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

/** What of the screen is over and under a searched list in its sheet. */
const AROUND = 170

/** The host's projects to search, and any other folder by its whole path. */
export function Folders({ choices, chosen, onChoose }: FoldersProps) {
  const styles = useStyles()
  const height = useSearchedHeight()
  const [typed, setTyped] = useState('')
  const found = searchFolders(choices, typed)
  return (
    <View style={[styles.searched, { height }]}>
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

/** As high as a searched list may be with the keyboard up or not. */
function useSearchedHeight(): number {
  const { height } = useWindowDimensions()
  const keyboard = useKeyboardState((state) => (state.isVisible ? state.height : 0))
  return Math.min(height * 0.6, height - keyboard - AROUND)
}

interface ModelsProps {
  /** The program whose models they are. */
  program: ListedModels | null
  /** The host's local models, for a program that runs on them; null where the host says nothing of them. */
  local: ListedLocal | null
  chosen: string | null
  onChoose: (model: string | null) => void
}

/**
 * The program's default and its models, by the desktop picker's rules
 * (`core/src/modelList.ts`): a short list has its search behind Other, and the
 * providers of one with several fold.
 */
export function Models({ program, local, chosen, onChoose }: ModelsProps) {
  const styles = useStyles()
  const height = useSearchedHeight()
  const [typed, setTyped] = useState('')
  const list = modelList(program, local)
  const [asked, setSearching] = useState(false)
  const searching = asked || list.searchable
  const rows = modelRows(list, chosen, typed)
  /** The providers opened and closed since the list was shown, and what was chosen then. */
  const [toggled, setToggled] = useState<ReadonlyMap<string, boolean>>(() => new Map())
  const [startedWith] = useState(() => (chosen === null ? [] : [chosen]))
  const groups = foldGroups(list, rows, typed, startedWith, toggled)
  const row = ({ model, name, provider, typed: own, fit, size }: ModelChoice, group: string | null) => (
    <OptionRow
      key={own ? 'typed' : `model:${model ?? ''}`}
      name={name}
      detail={group === FAVORITES ? (provider ?? undefined) : fit}
      size={size}
      chosen={!own && model === chosen}
      onPress={() => onChoose(model)}
    />
  )
  if (!searching) {
    return (
      <ScrollView nestedScrollEnabled style={[styles.options, { maxHeight: height }]} contentContainerStyle={styles.list}>
        {rows.flatMap(({ name, choices }) => choices.map((choice) => row(choice, name)))}
        {list.looking === true && <Looking />}
        <OptionRow name="Other…" chosen={false} onPress={() => setSearching(true)} />
      </ScrollView>
    )
  }
  return (
    <View style={[styles.searched, { height }]}>
      <Search placeholder="Search or type a model" value={typed} onChange={setTyped} />
      <SectionList
        sections={groups.map(({ name, choices, open }) => ({ name, open, count: choices.length, data: open === false ? [] : choices }))}
        keyExtractor={({ model, typed: own }) => (own ? 'typed' : `model:${model ?? ''}`)}
        keyboardShouldPersistTaps="handled"
        nestedScrollEnabled
        stickySectionHeadersEnabled={false}
        style={styles.found}
        contentContainerStyle={styles.list}
        // What was typed stands apart from the group over it.
        renderSectionHeader={({ section: { name, data, open, count } }) =>
          name === null ? (
            data[0]?.typed === true && rows.length > 1 ? <View style={styles.group} /> : null
          ) : open === undefined ? (
            <Text size="label" tone="fgMuted" numberOfLines={1} accessibilityRole="header" style={styles.group}>
              {name}
            </Text>
          ) : (
            <ProviderRow name={name} count={count} open={open} onPress={() => setToggled((before) => new Map(before).set(name, !open))} />
          )
        }
        renderItem={({ item, section }) => row(item, section.name)}
        ListFooterComponent={list.looking === true && typed.trim() === '' ? <Looking /> : undefined}
      />
    </View>
  )
}

/** A provider's name, which opens and closes its models. */
function ProviderRow({ name, count, open, onPress }: { name: string; count: number; open: boolean; onPress: () => void }) {
  const styles = useStyles()
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityState={{ expanded: open }}
      onPress={onPress}
      style={({ pressed }) => [styles.option, pressed && styles.pressed]}
    >
      <Text size="label" tone="fgMuted" numberOfLines={1} style={styles.text}>
        {name}
      </Text>
      <Text size="small" tone="fgSubtle">
        {count}
      </Text>
    </Pressable>
  )
}

/** Under Local before the host's first look at its disk is done. */
function Looking() {
  const styles = useStyles()
  return (
    <View>
      <Text size="label" tone="fgMuted" accessibilityRole="header" style={styles.group}>
        {LOCAL_GROUP}
      </Text>
      <Text size="secondary" tone="fgSubtle" style={styles.none}>
        Looking…
      </Text>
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
  detail: { flexDirection: 'row', flexWrap: 'wrap', columnGap: space.md },
  searched: { gap: space.sm },
  group: { paddingHorizontal: space.xl, paddingTop: space.md, paddingBottom: space.xs },
  found: { flex: 1, marginHorizontal: -space.xl },
  none: { paddingVertical: space.md, paddingHorizontal: space.xl }
}))
