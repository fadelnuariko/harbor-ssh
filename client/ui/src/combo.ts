import { choices } from './groups'

// Turns a text field into a select that can also be typed in: it lists the given names, narrows them while typing and offers to create the typed one.
export function combo(input: HTMLInputElement, names: () => string[]) {
  const dialog = input.closest('dialog')!
  const menu = document.createElement('div')
  menu.className = 'menu'
  menu.id = input.id + 'Menu'
  menu.setAttribute('role', 'listbox')
  menu.hidden = true
  // Inside the dialog, because a modal dialog makes everything outside it inert.
  dialog.append(menu)
  input.classList.add('combo')
  input.setAttribute('role', 'combobox')
  input.setAttribute('aria-autocomplete', 'list')
  input.setAttribute('aria-controls', menu.id)
  input.ariaExpanded = 'false'
  let active = -1
  const options = () => [...menu.children] as HTMLElement[]
  function mark(next: number) {
    const all = options()
    active = next
    all.forEach((o, i) => o.ariaSelected = String(i === active))
    const current = all[active]
    if (!current) return input.removeAttribute('aria-activedescendant')
    input.setAttribute('aria-activedescendant', current.id)
    current.scrollIntoView({ block: 'nearest' })
  }
  function close() {
    menu.hidden = true
    input.ariaExpanded = 'false'
    mark(-1)
  }
  function pick(value: string) {
    input.value = value
    close()
  }
  // Opened without typing it lists every name, like a select. While typing it narrows to the text and nothing is
  // highlighted, so Enter keeps what was typed.
  function open(typing: boolean) {
    const text = typing ? input.value.trim() : ''
    const { matches, create } = choices(names(), text)
    const items = matches.map(n => ({ value: n, label: n, kind: '' }))
    if (!text) items.unshift({ value: '', label: 'No category', kind: 'none' })
    if (create) items.push({ value: create, label: `Create “${create}”`, kind: 'create' })
    menu.replaceChildren(...items.map((item, i) => {
      const option = document.createElement('div')
      option.id = `${menu.id}${i}`
      option.setAttribute('role', 'option')
      option.dataset.value = item.value
      option.textContent = item.label
      option.className = item.kind
      return option
    }))
    const box = input.getBoundingClientRect()
    const below = innerHeight - box.bottom - 12
    const above = box.top - 12
    const up = below < 130 && above > below
    Object.assign(menu.style, {
      left: `${box.left}px`, width: `${box.width}px`, maxHeight: `${Math.min(220, up ? above : below)}px`,
      top: up ? '' : `${box.bottom + 4}px`, bottom: up ? `${innerHeight - box.top + 4}px` : ''
    })
    menu.hidden = false
    input.ariaExpanded = 'true'
    mark(text ? -1 : items.findIndex(item => item.value.toLowerCase() === input.value.trim().toLowerCase()))
  }
  // Keeps the focus in the field, so choosing with the mouse does not close the list first.
  menu.onmousedown = event => {
    event.preventDefault()
    const option = (event.target as HTMLElement).closest<HTMLElement>('[role=option]')
    if (option) pick(option.dataset.value ?? '')
  }
  input.addEventListener('pointerdown', () => { if (menu.hidden) open(false) })
  input.addEventListener('input', () => open(true))
  input.addEventListener('blur', close)
  dialog.addEventListener('close', close)
  dialog.addEventListener('scroll', close)
  addEventListener('resize', close)
  input.addEventListener('keydown', event => {
    if (event.isComposing) return
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault()
      if (menu.hidden) return open(false)
      const count = options().length
      const step = event.key === 'ArrowDown' ? 1 : -1
      if (count) mark(((active < 0 && step < 0 ? 0 : active) + step + count) % count)
    } else if (menu.hidden) return
    else if (event.key === 'Enter' && active >= 0) {
      event.preventDefault()
      pick(options()[active].dataset.value ?? '')
    } else if (event.key === 'Escape') {
      // Closes the list only; a second Escape closes the dialog.
      event.preventDefault()
      close()
    }
  })
}
