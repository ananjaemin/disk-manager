#!/usr/bin/env node
import { spawn } from 'node:child_process'
import readline from 'node:readline/promises'
import { parseArgs } from 'node:util'
import { clean, needsDiscard, refuse } from './clean.ts'
import { CONFIG_FILE, type Config, loadConfig } from './config.ts'
import { renderItem, renderOutcomes, renderPlan, sizeText, total } from './render.ts'
import { KINDS, scan } from './scan.ts'
import { loadPlan, readLog, readSamples, savePlan, saveSample } from './store.ts'
import { setTimer } from './timer.ts'
import type { Kind } from './types.ts'
import { DAY, diskSpace, gib, iso, tilde } from './util.ts'

const HELP = `disk-manager: find what fills a developer Mac and delete it only after you confirm.

  scan [--kind ${KINDS.join(',')}]
                          measure and explain; deletes nothing
  show <id>               everything known about one item of the latest scan
  clean <plan> <id>...    check the items again, then delete them
      --confirmed         a person has approved exactly these items (needed without a terminal)
      --discard           one item: back up its unsaved work, then delete it
  log [text]              what was deleted, when, and how to get it back
  status                  free space now and over time
  sample                  record free space once
  timer on|off            record free space every hour with a launch agent

  --host <name>           run on another Mac from the config
  --json                  machine-readable output

Config: ${tilde(CONFIG_FILE)}`

const quote = (s: string) => `'${s.replaceAll("'", `'\\''`)}'`

function remote(config: Config, name: string, args: string[]): Promise<number> {
  const host = config.hosts[name]
  if (!host) throw new Error(`no host "${name}" in ${tilde(CONFIG_FILE)}`)
  const command = `${host.command} ${args.map(quote).join(' ')}`
  const child = spawn('ssh', ['-o', 'BatchMode=yes', '-o', 'ServerAliveInterval=30', host.ssh, `zsh -lc ${quote(command)}`], { stdio: 'inherit' })
  return new Promise((resolve, reject) => {
    child.on('error', reject)
    child.on('exit', (code) => resolve(code ?? 1))
  })
}

async function main(): Promise<number> {
  const argv = process.argv.slice(2)
  const { values, positionals } = parseArgs({
    args: argv, allowPositionals: true,
    options: {
      kind: { type: 'string' }, host: { type: 'string' }, json: { type: 'boolean' },
      confirmed: { type: 'boolean' }, discard: { type: 'boolean' }, help: { type: 'boolean', short: 'h' },
    },
  })
  const [command, ...rest] = positionals
  if (values.help || !command) {
    console.log(HELP)
    return 0
  }
  const config = loadConfig()
  if (values.host !== undefined) {
    const at = argv.findIndex((a) => a === '--host' || a.startsWith('--host='))
    return remote(config, values.host, argv.toSpliced(at, argv[at] === '--host' ? 2 : 1))
  }
  const print = (data: unknown, text: string) => console.log(values.json ? JSON.stringify(data, null, 1) : text)
  const progress = (message: string) => void process.stderr.write(`... ${message}\n`)

  switch (command) {
    case 'scan': {
      const kinds = (values.kind?.split(',') ?? KINDS) as Kind[]
      const unknown = kinds.filter((k) => !KINDS.includes(k))
      if (unknown.length) throw new Error(`unknown kind ${unknown.join(', ')}`)
      const plan = await scan(config, kinds, progress)
      savePlan(plan)
      print(plan, renderPlan(plan))
      return 0
    }
    case 'show': {
      const item = loadPlan('latest').items.find((i) => i.id === rest[0])
      if (!item) throw new Error(`${rest[0] ?? 'that item'} is not in the latest scan`)
      print(item, renderItem(item))
      return 0
    }
    case 'clean': {
      const [planId, ...ids] = rest
      if (!planId || !ids.length) throw new Error('usage: disk-manager clean <plan> <id>...')
      if (planId === 'latest') throw new Error('name the plan the person saw: `latest` may be a newer one')
      const plan = loadPlan(planId)
      const unique = [...new Set(ids)]
      if (!values.confirmed) {
        if (!process.stdin.isTTY) throw new Error('nothing was deleted: show the items to a person, then pass --confirmed')
        const chosen = plan.items.filter((i) => unique.includes(i.id) && !refuse(plan, i, values.discard ?? false))
        if (!chosen.length) throw new Error('none of these can be deleted: see `disk-manager show <id>`')
        console.log(chosen.map(renderItem).join('\n\n'))
        if (chosen.some(needsDiscard)) console.log('\nUnsaved work in it will be backed up first.')
        const prompt = readline.createInterface({ input: process.stdin, output: process.stdout })
        const answer = await prompt.question(`\nDelete ${chosen.length} item(s), ${sizeText(total(chosen))}? Type yes: `)
        prompt.close()
        if (answer.trim() !== 'yes') {
          console.log('Nothing was deleted.')
          return 1
        }
      }
      const result = await clean(config, plan, unique, values.discard ?? false, progress)
      print(result, renderOutcomes(result.outcomes, result.before, result.after))
      return result.outcomes.every((o) => o.status === 'deleted') ? 0 : 1
    }
    case 'log': {
      const text = rest.join(' ').toLowerCase()
      const found = readLog().filter((e) => e.event !== 'start' && JSON.stringify(e.item).toLowerCase().includes(text)).slice(-20)
      print(found, found.map((e) => `${e.at.slice(0, 16)}  ${e.event}${e.freed !== undefined ? `, freed ${gib(Math.max(0, e.freed))}` : ''}${e.error ? `: ${e.error}` : ''}${e.backup ? `, backup ${tilde(e.backup)}` : ''}\n${renderItem(e.item)}`).join('\n\n') || 'Nothing found.')
      return 0
    }
    case 'status': {
      const { free, total: size } = diskSpace()
      const samples = readSamples()
      const ago = (days: number) => samples.findLast((s) => Date.now() - Date.parse(s.at) >= days * DAY)?.free ?? null
      const data = { free, total: size, dayAgo: ago(1), weekAgo: ago(7) }
      const change = (then: number | null) => (then === null ? 'not recorded yet' : `${free >= then ? '+' : '-'}${gib(Math.abs(free - then))}`)
      print(data, `${gib(free)} free of ${gib(size)}\nsince yesterday: ${change(data.dayAgo)}\nsince last week: ${change(data.weekAgo)}`)
      return 0
    }
    case 'sample':
      saveSample({ at: iso(Date.now()), free: diskSpace().free })
      return 0
    case 'timer':
      if (rest[0] !== 'on' && rest[0] !== 'off') throw new Error('usage: disk-manager timer on|off')
      console.log(await setTimer(rest[0] === 'on'))
      return 0
    default:
      throw new Error(`unknown command ${command}`)
  }
}

main().then(
  (code) => (process.exitCode = code),
  (error: Error) => {
    console.error(`disk-manager: ${error.message}`)
    process.exitCode = 1
  },
)
