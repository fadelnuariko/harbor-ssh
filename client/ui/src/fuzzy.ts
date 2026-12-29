export function fuzzy(query: string, value: string): boolean {
  const text = value.toLowerCase()
  let start = 0
  for (const char of query.trim().toLowerCase()) {
    const index = text.indexOf(char, start)
    if (index < 0) return false
    start = index + char.length
  }
  return true
}
