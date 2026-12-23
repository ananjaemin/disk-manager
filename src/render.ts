import type { Outcome } from './clean.ts'
import type { Item, Kind, Plan } from './types.ts'
import { gib, idleDays, tilde } from './util.ts'

const TITLES: Record<Kind, string> = {
  cache: 'Caches', model: 'Downloaded models', worktree: 'Git worktrees',
  simulator: 'iOS simulators', runtime: 'Simulator runtimes', emulator: 'Android emulators',
}

export function sizeText({ min, max }: Item['size']): string {
  if (min === null) return `up to ${gib(max)}`
  // Under 10% apart is the same number to a reader.
  return max - min < max * 0.1 ? gib(max) : `${gib(min)} to ${gib(max)}`
}

export function total(items: Item[]): Item['size'] {
  return { min: items.reduce((sum, i) => sum + (i.size.min ?? 0), 0), max: items.reduce((sum, i) => sum + i.size.max, 0) }
}

function lastUsed(item: Item): string {
  const days = idleDays(item.lastActivity?.at)
  return days === null ? 'no activity found' : `last activity ${days === 0 ? 'today' : `${days}d ago`} (${item.lastActivity!.source})`
}

export function renderPlan(plan: Plan): string {
  const out = [`${plan.host}: ${gib(plan.free)} free of ${gib(plan.total)}   plan ${plan.id}`, '']
  const section = (title: string, items: Item[], line: (item: Item) => string[]) => {
    if (!items.length) return
    out.push(title)
    for (const kind of Object.keys(TITLES) as Kind[]) {
      const own = items.filter((i) => i.kind === kind)
      if (!own.length) continue
      out.push(`  ${TITLES[kind]}: ${own.length}, ${sizeText(total(own))}`)
      for (const item of own) out.push(...line(item).map((l, i) => (i ? `        ${l}` : `    ${l}`)))
    }
    out.push('')
  }
  const head = (i: Item) => `${i.id}  ${sizeText(i.size).padEnd(14)} ${i.name}`
  section('READY TO DELETE', plan.items.filter((i) => i.verdict === 'ready'), (i) => [head(i), `${i.what}; ${lastUsed(i)}`])
  section('NEEDS A LOOK', plan.items.filter((i) => i.verdict === 'check'), (i) => [head(i), `${i.what}; ${lastUsed(i)}`, i.reasons.join('; ')])
  section('IN USE, NOT OFFERED', plan.items.filter((i) => i.verdict === 'blocked'), (i) => [head(i), i.reasons.join('; ')])
  if (plan.warnings.length) out.push('NOT CHECKED', ...plan.warnings.map((w) => `  ${w}`), '')
  return out.join('\n')
}

export function renderItem(item: Item): string {
  const row = (label: string, value: string) => `${label.padEnd(14)}${value}`
  return [
    `${item.name}  [${item.verdict}]`,
    row('What', item.what),
    ...(item.path ? [row('Where', tilde(item.path))] : []),
    row('Frees', sizeText(item.size)),
    row('Activity', lastUsed(item)),
    ...item.reasons.map((r, i) => row(i ? '' : 'Look at', r)),
    row('To restore', item.recovery),
    ...item.loses.slice(0, 12).map((l, i) => row(i ? '' : 'Lost for good', l)),
    ...(item.loses.length > 12 ? [row('', `and ${item.loses.length - 12} more`)] : []),
    ...item.history.slice(0, 8).map((h, i) =>
      row(i ? '' : 'History', `${h.at?.slice(0, 10) ?? '-'}  ${h.source}: ${h.title}${h.live ? ' (running)' : h.open ? ' (open)' : ''}  ${tilde(h.ref)}`)),
  ].join('\n')
}

export function renderOutcomes(outcomes: Outcome[], before: number, after: number): string {
  return [
    ...outcomes.map((o) => `${o.status.padEnd(8)} ${o.id}  ${o.name}\n         ${o.detail}${o.backup ? `\n         backup: ${tilde(o.backup)}` : ''}`),
    '',
    `Free space: ${gib(before)} -> ${gib(after)}`,
  ].join('\n')
}
