import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  FlatList,
  type LayoutChangeEvent,
  type ListRenderItemInfo,
  type ListViewToken,
  type NativeScrollEvent,
  type NativeSyntheticEvent,
  Pressable,
  StyleSheet,
  View
} from 'react-native'
import Animated, { Easing, FadeInDown, FadeOutDown } from 'react-native-reanimated'
import { Button } from '../../components/Button'
import { Fade, FADE } from '../../components/Fade'
import { Icon } from '../../components/Icon'
import { Spinner } from '../../components/Spinner'
import { Text } from '../../components/Text'
import { useStore } from '../../hosts'
import { SeenContext } from '../../pictures/context'
import { Cell } from '../../runtime/store'
import { control, makeStyles, motion, radius, space, TOUCH, useReducedMotion } from '../../theme'
import { AuthorContext, useAuthor } from './author'
import { type Conversation, DRAWN } from '../../../../core/src/chat/conversation'
import { type OpenRows, OpenRowsContext } from './Expandable'
import { gapOver, isNamed, type Row } from '../../../../core/src/chat/rows'
import { clock } from '../clock'
import { BACK, Filling } from './filling'
import { RowView } from './RowView'

/** This near the end, it follows what comes. */
const NEAR = 40
/** This far from it, there is a way back. */
const FAR = 120
/** How often it tries again to get to the end. */
const TRIES = 5
/** The widest a line of text runs. */
const WIDEST = 640

const EASE = Easing.bezier(...motion.curve)

/** Where a chat was left, and what was open in it, to come back to. */
export interface ChatPlace {
  atEnd: boolean
  offset: number
  readonly open: OpenRows['rows']
}

export const newPlace = (): ChatPlace => ({ atEnd: true, offset: 0, open: new Map() })

interface ChatProps {
  conversation: Conversation
  /** Where it was left, which it keeps up to date. */
  place: ChatPlace
  /** What stands under the last row. */
  foot: ReactNode
  /** How many texts the user has sent: at each, it goes to its end. */
  sends: number
  /** Whether the user is looking at it. */
  showing: boolean
  /** Its rows are on the screen and the user is looking at them: told again each time both come to be so. */
  onDrawn: () => void
}

/** A conversation, from its end. It stays at the end as more comes, unless the user has scrolled up. */
export function Chat({ conversation, place, foot, sends, showing, onDrawn }: ChatProps) {
  const styles = useStyles()
  const reduced = useReducedMotion()
  const { rows, earlier } = useStore(conversation.view)
  const author = useAuthor()
  const list = useRef<FlatList<Row>>(null)
  /**
   * Where the list is. `touched`: a finger or a throw has it. `moving`: how
   * many rows are changing their height. It follows nothing during either.
   * `dragged`: a finger moved it last, so its gliding on is the user's.
   */
  const at = useRef({ pinned: place.atEnd, touched: false, moving: 0, dragged: false, offset: 0, height: 0, content: 0 })
  /** Where it goes back to before it is seen, or null once it is there. */
  const back = useRef(place.atEnd ? null : place.offset)
  /** All that was drawn when it was left has to be there to go back to. */
  const [drawnAtFirst] = useState(() => (place.atEnd ? DRAWN : Math.max(DRAWN, rows.length)))
  const following = useRef<ReturnType<typeof setTimeout> | null>(null)
  const [placed, setPlaced] = useState(false)
  /** Counts the lists: one begins at the end again rather than go back through all that was read. */
  const [begun, setBegun] = useState(0)
  /** The last row there was when the user scrolled away, or null at the end. */
  const [leftAt, setLeftAt] = useState<string | null>(null)

  const toEnd = (animated: boolean) => {
    at.current.dragged = false
    list.current?.getScrollResponder()?.scrollToEnd({ animated })
  }
  /**
   * Goes to the end, and looks whether it got there: a new size is told
   * before the list has it, so the end it scrolls to can be the one before.
   * It gives up after `TRIES` that moved it nowhere.
   */
  const follow = (tries = TRIES) => {
    if (following.current !== null) clearTimeout(following.current)
    following.current = null
    const { pinned, touched, moving, offset, height, content } = at.current
    if (back.current !== null) return goBackTo()
    if (!pinned || touched || moving > 0 || height === 0 || content === 0) return
    const left = content - height - offset
    if (left < 1 || tries === 0) return setPlaced(true)
    const moves = placed && !reduced
    requestAnimationFrame(() => {
      const { pinned, touched, moving } = at.current
      if (pinned && !touched && moving === 0) toEnd(moves)
    })
    following.current = setTimeout(
      () => followNow.current(at.current.offset === offset ? tries - 1 : TRIES),
      moves ? 320 : 32
    )
  }
  const goBackTo = () => {
    const { height, content } = at.current
    if (back.current === null || height === 0 || content === 0) return
    const offset = Math.max(0, Math.min(back.current, content - height))
    back.current = null
    at.current.offset = offset
    list.current?.scrollToOffset({ offset, animated: false })
    setPlaced(true)
    look()
  }
  const followNow = useRef(follow)
  useEffect(() => {
    followNow.current = follow
  })
  useEffect(
    () => () => {
      if (following.current !== null) clearTimeout(following.current)
    },
    []
  )
  const look = () => {
    const { pinned, offset, height, content } = at.current
    Object.assign(place, { atEnd: pinned, offset })
    const far = !pinned && content - height - offset > FAR
    setLeftAt((left) => (far ? (left ?? rowsNow.current.at(-1)?.key ?? '') : null))
  }
  const settle = () => {
    const where = at.current
    where.pinned = where.content - where.height - where.offset < NEAR
    follow()
    look()
  }
  const letGo = () => {
    at.current.touched = false
    settle()
  }
  const rowsNow = useRef(rows)
  useEffect(() => {
    rowsNow.current = rows
  }, [rows])

  const scrolled = ({ nativeEvent }: NativeSyntheticEvent<NativeScrollEvent>) => {
    const where = at.current
    if (back.current !== null) return
    // Its sizes in here can be older than the ones it was told of below.
    const goesUp = nativeEvent.contentOffset.y < where.offset
    where.offset = nativeEvent.contentOffset.y
    if (placed && goesUp && where.offset < BACK * where.height) goBack()
    const near = where.content - where.height - where.offset < NEAR
    // Growing under the last row moves the end away too, and that is no scroll.
    if (where.touched || where.moving > 0) where.pinned = near
    else if (near) where.pinned = true
    look()
  }
  const grown = (_width: number, content: number) => {
    at.current.content = content
    follow()
    fill()
  }
  const laidOut = ({ nativeEvent }: LayoutChangeEvent) => {
    at.current.height = nativeEvent.layout.height
    follow()
    fill()
  }
  // A row stays drawn well past the screen's edges, so this is how it knows it is on it.
  const [seenRows] = useState(() => new Cell<ReadonlySet<string>>(new Set()))
  const nowSeen = useCallback(
    ({ viewableItems }: { viewableItems: ListViewToken[] }) => seenRows.set(new Set(viewableItems.map(({ key }) => key))),
    [seenRows]
  )
  const { open } = place
  const openRows = useMemo<OpenRows>(
    () => ({
      rows: open,
      // The line that was pressed stays where it is.
      changing: () => {
        at.current.moving++
      },
      changed: () => {
        if (--at.current.moving === 0) settleNow.current()
      }
    }),
    [open]
  )
  const settleNow = useRef(settle)
  useEffect(() => {
    settleNow.current = settle
  })

  const drawRow = useCallback(
    ({ item, index }: ListRenderItemInfo<Row>) => (
      <View style={[styles.column, styles[gapOver(rows[index - 1], item)]]}>
        <RowView row={item} conversation={conversation} named={isNamed(rows[index - 1], item)} />
      </View>
    ),
    [rows, conversation, styles]
  )
  const goBack = () => {
    if (earlier === 'more') conversation.showEarlier()
  }
  const [filling] = useState(() => new Filling(clock))
  const fill = () => {
    if (placed && earlier === 'more') filling.changed(() => at.current, () => conversation.showEarlier())
    else filling.stop()
  }
  const fillNow = useRef(fill)
  useEffect(() => {
    fillNow.current = fill
  })
  // Rows can come and change no height, as calls that join a run do.
  useEffect(() => {
    fillNow.current()
    return () => filling.stop()
  }, [placed, earlier, rows, conversation, filling])
  const drawn = useRef(onDrawn)
  useEffect(() => {
    drawn.current = onDrawn
  })
  useEffect(() => {
    if (placed && showing) drawn.current()
  }, [placed, showing])
  const jump = () => {
    const where = at.current
    const near = where.content - where.height - where.offset < 2 * where.height
    setLeftAt(null)
    if (near) {
      where.pinned = true
      where.touched = false
      return follow()
    }
    at.current = { ...where, pinned: true, touched: false, dragged: false, offset: 0, height: 0, content: 0 }
    setPlaced(false)
    conversation.showLatest()
    setBegun((count) => count + 1)
  }
  const jumpNow = useRef(jump)
  useEffect(() => {
    jumpNow.current = jump
  })
  const sentBefore = useRef(sends)
  useEffect(() => {
    if (sentBefore.current !== sends) jumpNow.current()
    sentBefore.current = sends
  }, [sends])
  const seen = leftAt === null ? -1 : rows.findIndex(({ key }) => key === leftAt)
  const unseen = seen < 0 ? 0 : rows.slice(seen + 1).filter(isNews).length
  return (
    <AuthorContext value={author}>
      <SeenContext value={seenRows}>
        <OpenRowsContext value={openRows}>
          <View style={styles.fill}>
            <FlatList
              key={begun}
              ref={list}
              data={rows}
              keyExtractor={({ key }) => key}
              renderItem={drawRow}
              // The end is found by drawing down to it, so all there is at first is drawn.
              initialNumToRender={drawnAtFirst}
              windowSize={9}
              onViewableItemsChanged={nowSeen}
              viewabilityConfig={ON_SCREEN}
              keyboardShouldPersistTaps="handled"
              removeClippedSubviews={false}
              maintainVisibleContentPosition={KEEP_PLACE}
              onScroll={scrolled}
              scrollEventThrottle={16}
              onScrollBeginDrag={() => {
                at.current.touched = true
                at.current.dragged = true
              }}
              onScrollEndDrag={letGo}
              onMomentumScrollBegin={() => {
                if (at.current.dragged) at.current.touched = true
              }}
              onMomentumScrollEnd={() => {
                if (at.current.dragged) letGo()
              }}
              onContentSizeChange={grown}
              onLayout={laidOut}
              ListHeaderComponent={
                <View style={[styles.column, styles.earlier]}>
                  {earlier === 'loading' && <Spinner />}
                  {earlier === 'failed' && (
                    <>
                      <Text size="small" tone="fgMuted">
                        Couldn’t load earlier messages
                      </Text>
                      <Button small label="Try again" onPress={() => conversation.showEarlier()} />
                    </>
                  )}
                </View>
              }
              ListFooterComponent={<View style={styles.column}>{foot}</View>}
              contentContainerStyle={[styles.content, { paddingBottom: space.lg }]}
              style={placed ? styles.placed : styles.unplaced}
              accessibilityLabel="Conversation"
            />
            <Fade toward="up" />
            {leftAt !== null && (
              <Animated.View
                entering={reduced ? undefined : FadeInDown.duration(motion.quick).easing(EASE).withInitialValues({ opacity: 0, transform: [{ translateY: 10 }] })}
                exiting={reduced ? undefined : FadeOutDown.duration(motion.quick)}
                style={[styles.jumpPlace, { bottom: space.md }]}
                pointerEvents="box-none"
              >
                <Pressable
                  accessibilityRole="button"
                  onPress={jump}
                  hitSlop={(TOUCH - control.smallButton) / 2}
                  style={styles.jump}
                >
                  {({ pressed }) => (
                    <>
                      <View style={[styles.ground, pressed && styles.pressed]} />
                      <Icon name="down" size={16} tone="fgMuted" />
                      <Text size="secondary">
                        Jump to latest
                        {unseen > 0 && <Text size="secondary" tone="fgMuted">{`  ${unseen} new`}</Text>}
                      </Text>
                    </>
                  )}
                </Pressable>
              </Animated.View>
            )}
          </View>
        </OpenRowsContext>
      </SeenContext>
    </AuthorContext>
  )
}

/** Any part of it, once the list is not flying past. */
const ON_SCREEN = { itemVisiblePercentThreshold: 0, minimumViewTime: 120 }

/** What is on the screen stays there as earlier rows come in over it. */
const KEEP_PLACE = { minIndexForVisible: 0 }

/** Whether a row is something the user has not seen: all but what the user said or answered. */
function isNews(row: Row): boolean {
  return row.kind === 'text' ? row.block.kind !== 'user' : row.kind !== 'answered'
}

const useStyles = makeStyles(({ colors, fills }) => ({
  fill: { flex: 1 },
  // Said outright: Android keeps the 0 of an opacity that is taken away.
  placed: { opacity: 1 },
  unplaced: { opacity: 0 },
  content: { paddingHorizontal: space.xl },
  column: { width: '100%', maxWidth: WIDEST, alignSelf: 'center' },
  none: { paddingTop: 0 },
  toAct: { paddingTop: space.xs },
  fromAct: { paddingTop: space.sm },
  apart: { paddingTop: 14 },
  // The first row begins under the fade.
  earlier: { minHeight: FADE, alignItems: 'center', justifyContent: 'center', gap: space.sm, paddingVertical: space.sm },
  jumpPlace: { position: 'absolute', left: 0, right: 0, alignItems: 'center' },
  jump: {
    height: control.smallButton,
    flexDirection: 'row',
    alignItems: 'center',
    gap: 7,
    paddingLeft: 11,
    paddingRight: 14,
    borderWidth: 1,
    borderColor: colors.border,
    borderRadius: radius.island,
    backgroundColor: colors.surfaceRaised
  },
  ground: { ...StyleSheet.absoluteFill, borderRadius: radius.key, backgroundColor: fills.plain, opacity: 0 },
  pressed: { opacity: 1 }
}))
