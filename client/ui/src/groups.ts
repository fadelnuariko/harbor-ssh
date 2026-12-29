export type Group<T> = { name: string; items: T[] }
// What a category field offers for the typed text: the names that contain it, and the text itself when it would be a new category.
export function choices(names: string[], typed: string) {
  const text = typed.trim()
  const key = text.toLowerCase()
  return { matches: names.filter(n => n.toLowerCase().includes(key)), create: text && !names.some(n => n.toLowerCase() === key) ? text : '' }
}
// The spelling already in use wins, so "prod" joins "Prod" instead of looking like a second category.
export function existing(names: string[], typed: string) {
  const text = typed.trim()
  return names.find(n => n.toLowerCase() === text.toLowerCase()) ?? text
}
// Named categories come first in alphabetical order, ignoring case. Hosts without one come last under an empty name.
export function groups<T extends { id: string; label: string }>(items: T[], categories: Record<string, string>): Group<T>[] {
  const named = new Map<string, Group<T>>()
  const rest: T[] = []
  for (const item of items) {
    const name = categories[item.id]?.trim()
    if (!name) { rest.push(item); continue }
    const key = name.toLowerCase()
    let group = named.get(key)
    if (!group) named.set(key, group = { name, items: [] })
    group.items.push(item)
  }
  const out = [...named.entries()].sort(([a], [b]) => a.localeCompare(b)).map(([, group]) => group)
  if (rest.length) out.push({ name: '', items: rest })
  for (const group of out) group.items.sort((a, b) => a.label.localeCompare(b.label, undefined, { sensitivity: 'base', numeric: true }))
  return out
}
