import { useCallback, useEffect, useRef, useState } from 'react'
import type { ListedModels, PiProvider, PiRun, PiSetup } from '@floti/core/types'
import type { PiPageProps } from '@floti/ui'
import type { HostConnection, HostSubscription } from '../../../shared/host/client'
import type { PiSetupWrote, PiTerminal } from '../../../shared/host/protocol'
import { readable } from './errors'

/**
 * Settings > Programs > Pi, wired: Pi's own configuration on the host Settings
 * shows (`piSetup:*`), read while the page is on screen and again whenever
 * that host says it changed, whoever changed it: this window, an agent, or a
 * terminal that ended.
 */
export interface PiSettingsDeps {
  /** The window's own connection to a host. */
  connection: (host: string) => Promise<HostConnection>
  /** What a launch on Pi is offered there, or null where the host has none. */
  models: (host: string) => Promise<ListedModels | null>
  /** Shows a plain terminal the host opened. */
  openTerminal: (host: string, terminal: PiTerminal) => void
  /** Says what was done, with a way to undo it. */
  undoable: (title: string, undo: () => Promise<string | null>) => void
}

export type PiSettings = Pick<
  PiPageProps,
  'setup' | 'providers' | 'models' | 'problem' | 'running' | 'onRun' | 'onChange' | 'onProbe' | 'onSaveServer' | 'onRemoveServer'
>

interface Read {
  host: string
  setup: PiSetup | null
  providers: readonly PiProvider[] | null
  models: ListedModels | null
  problem: string | null
  running: PiRun['command'] | null
}

const nothing = (host: string): Read => ({ host, setup: null, providers: null, models: null, problem: null, running: null })

/** The size a terminal starts with, until its panel says its own. */
const SIZE = { cols: 100, rows: 30 }

export function usePiSettings(deps: PiSettingsDeps, host: string | null): PiSettings {
  const [kept, setKept] = useState<Read>(() => nothing(host ?? ''))
  const current = useRef(deps)
  useEffect(() => {
    current.current = deps
  })

  /** Takes an answer of `on`, unless Settings shows another host by now. */
  const tell = useCallback(
    (on: string, change: Partial<Read>): void =>
      setKept((before) => (before.host === on ? { ...before, ...change } : before)),
    []
  )

  useEffect(() => {
    if (host === null) return
    let live = true
    let subscription: HostSubscription | null = null
    /** Counts the reads, so only the newest one's answers are taken. */
    let reads = 0
    const read = async (connection: HostConnection): Promise<void> => {
      const mine = ++reads
      const isNewest = (): boolean => live && mine === reads
      try {
        const setup = await connection.request('piSetup:get', null)
        if (!isNewest()) return
        tell(host, { setup })
        const providers = await connection.request('piSetup:providers', null)
        if (!isNewest()) return
        tell(host, { providers })
        // After the providers, for which the host has read the list again.
        const models = await current.current.models(host)
        if (isNewest()) tell(host, { models })
      } catch (error) {
        if (isNewest()) tell(host, { problem: readable(error) })
      }
    }
    const begin = async (): Promise<void> => {
      setKept((before) => (before.host === host ? { ...before, problem: null } : nothing(host)))
      try {
        const connection = await current.current.connection(host)
        if (!live) return
        subscription = connection.subscribe('piSetup:changed', {
          snapshot: () => undefined,
          event: () => void read(connection),
          error: () => undefined
        })
        await read(connection)
      } catch (error) {
        if (live) tell(host, { problem: readable(error) })
      }
    }
    void begin()
    return () => {
      live = false
      subscription?.unsubscribe()
    }
  }, [host, tell])

  /** Does `work` on the host's connection; a refusal is said on the page. */
  const doing = useCallback(
    async (work: (connection: HostConnection, on: string) => Promise<void>): Promise<void> => {
      if (host === null) return
      tell(host, { problem: null })
      try {
        await work(await current.current.connection(host), host)
      } catch (error) {
        tell(host, { problem: readable(error) })
      }
    },
    [host, tell]
  )

  /** Undoes the change numbered `undo` on `on`. */
  const undoOn = useCallback(
    (on: string, undo: number) => async (): Promise<string | null> => {
      try {
        const setup = await (await current.current.connection(on)).request('piSetup:undo', { undo })
        tell(on, { setup })
        return null
      } catch (error) {
        return readable(error)
      }
    },
    [tell]
  )

  const took = useCallback(
    (on: string, title: string, undo: PiSetupWrote['undo']): void => {
      if (undo !== null) current.current.undoable(title, undoOn(on, undo))
    },
    [undoOn]
  )

  const onRun = useCallback<PiSettings['onRun']>(
    (run) =>
      void doing(async (connection, on) => {
        tell(on, { running: run.command })
        try {
          const { terminal, undo } = await connection.request('piSetup:run', { run, ...SIZE })
          if (terminal !== null) current.current.openTerminal(on, terminal)
          if (run.command === 'remove') took(on, `Removed ${run.source}`, undo)
        } finally {
          tell(on, { running: null })
        }
      }),
    [doing, tell, took]
  )

  const onChange = useCallback<PiSettings['onChange']>(
    ({ favorites = null, tools = null, extensions = null }) =>
      void doing(async (connection, on) => {
        const { setup } = await connection.request('piSetup:change', { favorites, tools, extensions })
        tell(on, { setup })
      }),
    [doing, tell]
  )

  const onProbe = useCallback<PiSettings['onProbe']>(
    async (request) => {
      try {
        return await (await current.current.connection(host ?? '')).request('piSetup:probe', request)
      } catch (error) {
        return readable(error)
      }
    },
    [host]
  )

  const onSaveServer = useCallback<PiSettings['onSaveServer']>(
    async (draft) => {
      if (host === null) return null
      try {
        const { setup } = await (await current.current.connection(host)).request('piSetup:saveServer', draft)
        tell(host, { setup })
        return null
      } catch (error) {
        return readable(error)
      }
    },
    [host, tell]
  )

  const onRemoveServer = useCallback<PiSettings['onRemoveServer']>(
    ({ id, name }) =>
      void doing(async (connection, on) => {
        const { setup, undo } = await connection.request('piSetup:removeServer', { id })
        tell(on, { setup })
        took(on, `Removed ${name}`, undo)
      }),
    [doing, tell, took]
  )

  const { setup, providers, models, problem, running } = kept.host === host ? kept : nothing('')
  return { setup, providers, models, problem, running, onRun, onChange, onProbe, onSaveServer, onRemoveServer }
}
