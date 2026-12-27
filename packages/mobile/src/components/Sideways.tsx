import { useState } from 'react'
import { ScrollView, type ScrollViewProps } from 'react-native'
import { OwnSwipe } from './OwnSwipe'

/** What may be wider than its place, and is scrolled sideways only then: otherwise a finger on it is not its own. */
export function Sideways({ onLayout, children, ...rest }: Omit<ScrollViewProps, 'horizontal' | 'scrollEnabled' | 'onContentSizeChange'>) {
  const [room, setRoom] = useState(0)
  const [wide, setWide] = useState(0)
  return (
    <OwnSwipe>
      <ScrollView
        horizontal
        nestedScrollEnabled
        scrollEnabled={wide > room + 1}
        onLayout={(event) => {
          setRoom(event.nativeEvent.layout.width)
          onLayout?.(event)
        }}
        onContentSizeChange={setWide}
        {...rest}
      >
        {children}
      </ScrollView>
    </OwnSwipe>
  )
}
