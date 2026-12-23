import fs from 'node:fs'
import path from 'node:path'
import type { Item } from '../types.ts'
import { isProtected } from '../config.ts'
import { children, exists, hash, HOME, idleDays, iso, run } from '../util.ts'
import { type Context, itemId, Judge, wanted } from './context.ts'

interface Device {
  udid: string
  name: string
  state: string
  isAvailable: boolean
  dataPath: string
  dataPathSize?: number
  lastUsedAt?: string
  lastBootedAt?: string
}

interface Runtime {
  identifier: string
  runtimeIdentifier: string
  build: string
  version: string
  sizeBytes: number
  deletable: boolean
  lastUsedAt?: string
  state: string
}

const LATEST = (a?: string, b?: string): string | null => ([a, b].filter(Boolean) as string[]).sort().at(-1) ?? null
const seen = (days: number | null) => (days === null ? 'no record of use' : days === 0 ? 'used today' : `last used ${days} day(s) ago`)

async function simctl<T>(ctx: Context, ...args: string[]): Promise<T | null> {
  const result = await run('xcrun', ['simctl', ...args], { timeout: 120_000 })
  if (result.code === 0) return JSON.parse(result.stdout) as T
  // Macs without Xcode have no simulators to report.
  if (!/unable to find utility/.test(result.stderr)) ctx.warn(`simctl ${args[0]} failed: ${result.stderr.trim().split('\n')[0]}`)
  return null
}

export async function simulators(ctx: Context): Promise<Item[]> {
  const listed = await simctl<{ devices: Record<string, Device[]> }>(ctx, 'list', 'devices', '-j')
  if (!listed) return []
  const items: Item[] = []
  for (const [runtime, devices] of Object.entries(listed.devices)) {
    for (const device of devices) {
      const id = itemId('simulator', device.udid)
      const reported = device.dataPathSize ?? 0
      if (!wanted(ctx, id) || (reported < 200 * 2 ** 20 && !ctx.only)) continue
      const folder = path.dirname(device.dataPath)
      if (isProtected(ctx.config, folder)) continue
      const at = LATEST(device.lastUsedAt, device.lastBootedAt)
      const idle = idleDays(at, ctx.now)
      const use = ctx.usage.of(folder)
      const judge = new Judge()
      judge.block(device.state !== 'Shutdown', `it is ${device.state.toLowerCase()}`)
      judge.block(use.active.length, `in use by ${use.active.slice(0, 3).join(', ')}`)
      judge.block(ctx.usage.busy.length, `tests are running: ${ctx.usage.busy.slice(0, 3).join(', ')}`)
      judge.doubt(idle === null || idle < ctx.config.idleDays.device, seen(idle))
      judge.references(await ctx.usage.references(device.udid, device.name))
      const size = exists(folder) ? await ctx.measure(folder) : { min: reported, max: reported }
      const os = runtime.split('.').at(-1)!.replace('-', ' ').replaceAll('-', '.')
      items.push({
        id, kind: 'simulator', name: device.name, path: folder,
        size: { min: size.min, max: size.max },
        what: `iOS Simulator device (${os})${device.isAvailable ? '' : ', its runtime is gone'}`,
        lastActivity: at ? { at, source: 'simctl' } : null,
        verdict: judge.verdict, reasons: judge.reasons,
        recovery: 'Create a new simulator with the same model.',
        loses: ['apps installed in it, their data and logins'],
        history: [], facts: { udid: device.udid, state: device.state, runtime: os, available: device.isAvailable },
        fingerprint: hash(device.udid, device.state, at),
        action: { type: 'simulator', udid: device.udid },
      })
    }
  }
  return items
}

export async function runtimes(ctx: Context): Promise<Item[]> {
  const [listed, devices] = [
    await simctl<Record<string, Runtime>>(ctx, 'runtime', 'list', '-j'),
    await simctl<{ devices: Record<string, Device[]> }>(ctx, 'list', 'devices', '-j'),
  ]
  if (!listed || !devices) return []
  const match = await run('xcrun', ['simctl', 'runtime', 'match', 'list', '-j'], { timeout: 60_000 })
  const booted = Object.values(devices.devices).flat().filter((d) => d.state !== 'Shutdown')
  const items: Item[] = []
  for (const runtime of Object.values(listed)) {
    const id = itemId('runtime', runtime.identifier)
    if (!wanted(ctx, id) || !runtime.deletable) continue
    const own = (devices.devices[runtime.runtimeIdentifier] ?? []).filter((d) => d.lastUsedAt || d.lastBootedAt)
    const idle = idleDays(runtime.lastUsedAt, ctx.now)
    const judge = new Judge()
    // simctl may shut down booted simulators while it deletes a runtime, whichever one they use.
    judge.block(booted.length, `simulators are running: ${booted.map((d) => d.name).join(', ')}`)
    judge.block(ctx.usage.busy.length, `tests are running: ${ctx.usage.busy.slice(0, 3).join(', ')}`)
    judge.doubt(match.code !== 0, 'could not tell which runtime the installed Xcode uses')
    judge.doubt(match.stdout.includes(runtime.build), 'the installed Xcode uses it')
    judge.doubt(idle !== null && idle < ctx.config.idleDays.runtime, seen(idle))
    judge.doubt(own.length, `used by ${own.length} simulator(s): ${own.slice(0, 3).map((d) => d.name).join(', ')}`)
    items.push({
      id, kind: 'runtime', name: `${runtime.version} (${runtime.build})`, path: null,
      size: { min: runtime.sizeBytes, max: runtime.sizeBytes },
      what: `Simulator runtime ${runtime.runtimeIdentifier.split('.').at(-1)}`,
      lastActivity: runtime.lastUsedAt ? { at: runtime.lastUsedAt, source: 'simctl' } : null,
      verdict: judge.verdict, reasons: judge.reasons,
      recovery: 'Download it again in Xcode Settings > Components. Beta builds may no longer be offered.',
      loses: [], history: [], facts: { build: runtime.build, state: runtime.state },
      fingerprint: hash(runtime.identifier, own.map((d) => d.udid)),
      action: { type: 'runtime', id: runtime.identifier },
    })
  }
  return items
}

export async function emulators(ctx: Context): Promise<Item[]> {
  const root = path.join(HOME, '.android/avd')
  const items: Item[] = []
  for (const folder of children(root).filter((f) => f.endsWith('.avd'))) {
    const id = itemId('emulator', folder)
    if (!wanted(ctx, id) || isProtected(ctx.config, folder)) continue
    const name = path.basename(folder, '.avd')
    const newest = Math.max(...children(folder).map((f) => fs.lstatSync(f).mtimeMs), 0)
    const at = newest ? iso(newest) : null
    const idle = idleDays(at, ctx.now)
    const use = ctx.usage.of(folder)
    const judge = new Judge()
    judge.block(use.active.length, `in use by ${use.active.slice(0, 3).join(', ')}`)
    judge.block(ctx.usage.busy.length, `tests are running: ${ctx.usage.busy.slice(0, 3).join(', ')}`)
    judge.doubt(idle === null || idle < ctx.config.idleDays.device, seen(idle))
    judge.references(await ctx.usage.references(name))
    const size = await ctx.measure(folder)
    items.push({
      id, kind: 'emulator', name, path: folder,
      size: { min: size.min, max: size.max },
      what: 'Android emulator',
      lastActivity: at ? { at, source: 'newest file' } : null,
      verdict: judge.verdict, reasons: judge.reasons,
      recovery: 'Create a new emulator in Android Studio.',
      loses: ['apps installed in it, their data and logins'],
      history: [], facts: { idleDays: idle },
      fingerprint: hash(folder, at),
      action: { type: 'emulator', path: folder, ini: path.join(root, `${name}.ini`) },
    })
  }
  return items
}
