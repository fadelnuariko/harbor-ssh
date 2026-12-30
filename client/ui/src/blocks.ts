// A command block is what one entered command put on screen: its prompt line up to the line before the next prompt.
// `starts` are the buffer lines where Enter was pressed, `line` is the line that was clicked and `cursor` the line being typed on.
export function block(starts: number[], line: number, cursor: number) {
  const sorted = [...new Set(starts)].filter(s => s >= 0 && s <= cursor).sort((a, b) => a - b)
  let index = sorted.length - 1
  while (index >= 0 && sorted[index] > line) index--
  if (index < 0) return undefined
  const start = sorted[index]
  // The newest block stops above the line where the next command is typed.
  const end = index + 1 < sorted.length ? sorted[index + 1] - 1 : cursor - 1
  return { start, end: Math.max(start, end) }
}
