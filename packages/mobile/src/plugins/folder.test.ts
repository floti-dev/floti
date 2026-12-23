import { posix } from 'node:path'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { pluginFiles } from '../native/storage'
import { folderNames, isUnder } from './folder'

const phone = vi.hoisted(() => ({ deleted: [] as string[] }))

vi.mock('expo-secure-store', () => ({ WHEN_UNLOCKED_THIS_DEVICE_ONLY: 0 }))
vi.mock('../native/keys', () => ({ THIS_PHONE_ONLY: {} }))
/** Folders as the phone has them: a path with `..` in it is resolved. */
vi.mock('expo-file-system', () => {
  const uriOf = (parts: (string | { uri: string })[]) =>
    `file://${posix.resolve('/', ...parts.map((part) => (typeof part === 'string' ? part : part.uri.slice('file://'.length))))}`
  class Directory {
    uri: string
    exists = true
    constructor(...parts: (string | { uri: string })[]) {
      this.uri = uriOf(parts)
    }
    delete = () => void phone.deleted.push(this.uri)
  }
  return { Directory, File: Directory, Paths: { document: { uri: 'file:///app/files' } } }
})

const NOT_IDS = ['../..', '..', '.', '', '/etc', 'C:\\Windows', 'a/b', '%2e%2e']

beforeEach(() => void phone.deleted.splice(0))

describe('the folder of what is kept of a plugin', () => {
  it('is deleted alone, or all of its host with it', async () => {
    await pluginFiles.remove('h1', 'tasks')
    await pluginFiles.remove('h1')
    expect(phone.deleted).toEqual(['file:///app/files/plugins/h1/tasks', 'file:///app/files/plugins/h1'])
  })

  it.each(NOT_IDS)('is none for %j, as a plugin or as a host', async (name) => {
    await expect(pluginFiles.remove('h1', name)).rejects.toThrow()
    await expect(pluginFiles.remove(name, 'tasks')).rejects.toThrow()
    await expect(pluginFiles.remove(name)).rejects.toThrow()
    await expect(pluginFiles.load('h1', name)).rejects.toThrow()
    expect(phone.deleted).toEqual([])
    expect(() => folderNames('h1', name)).toThrow()
  })

  it('is strictly under the one it is in', () => {
    const parent = 'file:///app/files/plugins/'
    expect(isUnder(`${parent}h1/`, parent)).toBe(true)
    for (const uri of [parent, 'file:///app/files/plugins', 'file:///app/files/plugins-too/h1', `${parent}../h1`, `${parent}h1/%2E%2e`, `${parent}/h1`]) {
      expect(isUnder(uri, parent)).toBe(false)
    }
  })
})
