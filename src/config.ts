import fs from 'node:fs'
import path from 'node:path'
import { expand, exists, HOME, isInside } from './util.ts'

export interface Config {
  /** Folders searched for git repositories, up to three levels deep. */
  repoRoots: string[]
  /** Folders whose config and scripts may name a simulator, emulator or path in use. */
  referenceRoots: string[]
  /** Commands that mean automated tests are running, so simulators must not be touched. */
  busyCommands: string[]
  /** Untracked files that tools leave behind and nobody needs. Matched against the file name. */
  noise: string[]
  /** Paths that are never offered. */
  protect: string[]
  /** Days without activity before something stops counting as recent work. */
  idleDays: { worktree: number; device: number; runtime: number }
  /** Other Macs, reached over SSH. `command` starts disk-manager there. */
  hosts: Record<string, { ssh: string; command: string }>
}

export const CONFIG_FILE = path.join(process.env.XDG_CONFIG_HOME ?? path.join(HOME, '.config'), 'disk-manager/config.json')
export const STATE_DIR = process.env.DISK_MANAGER_STATE ?? path.join(HOME, '.local/state/disk-manager')

const COMMON_REPO_ROOTS = ['~/Developer', '~/Projects', '~/projects', '~/src', '~/code', '~/.t3/worktrees']

export const DEFAULTS: Config = {
  repoRoots: COMMON_REPO_ROOTS,
  referenceRoots: [],
  busyCommands: ['xcodebuild test', 'maestro.cli'],
  noise: ['^\\.watchman-cookie-', '^\\.DS_Store$'],
  protect: [],
  idleDays: { worktree: 3, device: 30, runtime: 60 },
  hosts: {},
}

export function loadConfig(file = CONFIG_FILE): Config {
  const own = exists(file) ? (JSON.parse(fs.readFileSync(file, 'utf8')) as Partial<Config>) : {}
  const unknown = Object.keys(own).filter((key) => !(key in DEFAULTS))
  if (unknown.length) throw new Error(`${file}: unknown setting ${unknown.join(', ')}`)
  const merged: Config = { ...DEFAULTS, ...own, idleDays: { ...DEFAULTS.idleDays, ...own.idleDays } }
  const real = (p: string) => (exists(p) ? fs.realpathSync.native(p) : path.resolve(p))
  const paths = (list: string[]) => [...new Set(list.map(expand).map(real))]
  return {
    ...merged,
    repoRoots: paths(merged.repoRoots).filter(exists),
    // A missing folder stays in the list so the search reports that it was incomplete.
    referenceRoots: paths(merged.referenceRoots),
    // Keep protected paths that do not exist: a typo must not silently drop protection.
    protect: paths(merged.protect),
  }
}

/** True when deleting `target` would touch a protected path, in either direction. */
export function isProtected(config: Config, target: string): boolean {
  return config.protect.some((p) => isInside(target, p) || isInside(p, target))
}
