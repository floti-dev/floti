import { expect, it } from 'vitest'
import { themeBy } from '../../theme/tokens'
import { argbOf, terminalColors } from './look'

it('a dark theme gives the terminal its own canvas and accent', () => {
  const theme = themeBy('floti-black')
  const { ground, cursor } = terminalColors(theme)
  expect(argbOf(ground)).toBe(argbOf(theme.colors.bg))
  expect(argbOf(cursor)).toBe(argbOf(theme.colors.accent))
})

it('a light theme leaves it its fixed look', () => {
  const light = { roles: themeBy('floti-black').roles, kind: 'light' } as const
  expect(terminalColors(light)).toMatchObject({ ground: '#11121a', text: '#c9d1d9', cursor: '#f0c674' })
})

it('a colour is Android’s int, opaque ones below zero', () => {
  expect(argbOf('#11121a') >>> 0).toBe(0xff11121a)
  expect(argbOf('#01020300')).toBe(0x00010203)
})
