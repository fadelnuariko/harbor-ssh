import { invoke, Channel } from '@tauri-apps/api/core'
import { Terminal, type IMarker } from '@xterm/xterm'
import { FitAddon } from '@xterm/addon-fit'
import './style.css'
import '@xterm/xterm/css/xterm.css'
import { fuzzy } from './fuzzy'
import { existing, groups } from './groups'
import { combo } from './combo'
import { block } from './blocks'

// sender is set only on servers shared by another account; those are read-only here.
type Host = { id: string; label: string; host: string; port: number; username: string; kind: 'password' | 'key'; tags: string; sender?: string; fingerprint?: string }
type Output = { type: 'data' | 'closed'; data: string }
const $ = <T extends HTMLElement = HTMLElement>(selector: string) => document.querySelector<T>(selector)!
const field = (name: string) => $<HTMLInputElement>('#' + name)
const address = (h: Host) => `${h.username}@${h.host}:${h.port}`
function button(text: string, title: string, action: () => void) {
  const b = document.createElement('button')
  b.textContent = text
  b.title = title
  b.onclick = action
  return b
}

const question = $<HTMLDialogElement>('#question')
let prompts = Promise.resolve(false)
function confirmAction(title: string, message: string, action: string) {
  prompts = prompts.then(() => new Promise<boolean>(resolve => {
    $('#question h2').textContent = title
    $('#question p').textContent = message
    const yes = $('#question [value=yes]')
    yes.textContent = action
    yes.className = action === 'Delete' ? 'danger' : 'primary'
    question.returnValue = 'no'
    question.onclose = () => resolve(question.returnValue === 'yes')
    question.showModal()
  }))
  return prompts
}

const vault = $<HTMLDialogElement>('#vault')
const editor = $<HTMLDialogElement>('#editor')
const search = field('search')
let hosts: Host[] = []
let team: Host[] = []
// The user's own grouping, saved in the vault. Covers personal hosts and servers shared by others.
let categories: Record<string, string> = {}
// Personal hosts this account shares, with the number of receiving accounts.
let outgoing: Record<string, number> = {}
async function refresh() {
  const listing = await invoke<{ hosts: Host[]; categories: Record<string, string> }>('list_hosts', {})
  hosts = listing.hosts
  categories = listing.categories
  render()
}
const shapes = {
  local: 'M4 3h16a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM4 13h16a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2v-4a2 2 0 0 1 2-2zM6 7h.01M6 17h.01',
  shared: 'M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2M9 3a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM22 21v-2a4 4 0 0 0-3-3.87M16 3.13a4 4 0 0 1 0 7.75',
  sent: 'M18 2a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM6 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM18 16a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM8.59 13.51l6.83 3.98M15.41 6.51l-6.82 3.98',
  open: 'M6 9l6 6 6-6',
  closed: 'M9 6l6 6-6 6'
}
function icon(shape: keyof typeof shapes, label = '') {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg')
  svg.setAttribute('viewBox', '0 0 24 24')
  svg.classList.add('icon')
  if (label) { svg.setAttribute('role', 'img'); svg.setAttribute('aria-label', label) }
  else svg.setAttribute('aria-hidden', 'true')
  const path = document.createElementNS('http://www.w3.org/2000/svg', 'path')
  path.setAttribute('d', shapes[shape])
  svg.append(path)
  return svg
}
function span(className: string, ...children: (Node | string)[]) {
  const node = document.createElement('span')
  node.className = className
  node.append(...children)
  return node
}
function hostRow(h: Host) {
  const shared = h.sender !== undefined
  const sent = shared ? 0 : outgoing[h.id] ?? 0
  const row = document.createElement('div')
  row.className = shared ? 'row shared' : 'row'
  const source = shared ? `Shared by ${h.sender} · device key ${h.fingerprint}`
    : sent ? `Your host · shared with ${sent} account${sent > 1 ? 's' : ''}` : 'Your host · only on this device'
  const open = button('', `Connect to ${address(h)}\n${source}${headed ? '\nDrag onto a category to move it' : ''}`, () => openTab(h))
  row.onpointerdown = event => {
    if (headed && event.button === 0 && event.pointerType !== 'touch') drag = { host: h, x: event.clientX, y: event.clientY }
  }
  if (drag?.ghost && drag.host.id === h.id) row.classList.add('moving')
  const name = span('name', span('', h.label))
  if (sent) name.append(icon('sent', 'Shared with others'))
  open.append(span('badge', icon(shared ? 'shared' : 'local', shared ? 'Shared with you' : 'Your host')), span('text', name, span('detail', address(h))))
  row.append(open, shared ? button('•••', `Details of ${h.label}`, () => group(h)) : button('•••', `Edit ${h.label}`, () => edit(h)))
  return row
}
let collapsed = new Set<string>()
try { collapsed = new Set(JSON.parse(localStorage.getItem('collapsed') ?? '[]') as string[]) } catch {}
// Category names in use, optionally leaving out one host so that its own category can be respelled.
const names = (except = '') => groups([...hosts, ...team].filter(h => h.id !== except), categories).filter(g => g.name).map(g => g.name)
// Dragging a row onto another category moves the host there. Built on pointer events, which behave the same in every
// desktop WebView; HTML5 drag and drop does not.
let drag: { host: Host; x: number; y: number; ghost?: HTMLElement; over?: HTMLElement } | undefined
let dropped = false
let headed = false
function render() {
  const list = $('#hosts')
  const all = [...hosts, ...team]
  const query = search.value.trim()
  const visible = all.filter(h => fuzzy(query, `${h.label} ${address(h)} ${h.tags} ${categories[h.id] ?? ''}`))
  const sections = groups(visible, categories)
  list.replaceChildren()
  // Headers appear only once the user has made a category; a search shows every match regardless of folded groups.
  headed = sections.some(g => g.name)
  // While a host is dragged there must be a place to drop it that takes it out of its category.
  if (drag?.ghost && !sections.some(g => !g.name)) sections.push({ name: '', items: [] })
  for (const g of sections) {
    const key = g.name.toLowerCase()
    const folded = headed && !query && collapsed.has(key)
    const section = document.createElement('div')
    section.className = 'section'
    section.dataset.category = g.name
    list.append(section)
    if (headed) {
      const head = button('', folded ? 'Show hosts' : 'Hide hosts', () => {
        if (!collapsed.delete(key)) collapsed.add(key)
        localStorage.setItem('collapsed', JSON.stringify([...collapsed]))
        render()
      })
      head.className = 'group'
      head.ariaExpanded = String(!folded)
      const title = document.createElement('small')
      title.textContent = g.name || 'Uncategorized'
      head.append(icon(folded ? 'closed' : 'open'), title, span('detail', g.items.length ? String(g.items.length) : 'Drop here'))
      section.append(head)
    }
    if (!folded) section.append(...g.items.map(hostRow))
  }
  if (!visible.length) list.textContent = all.length ? 'No matching hosts' : signedIn ? 'No hosts yet. Add one, or wait for a server to be shared with you.' : 'No saved hosts'
}
// The group under the pointer, unless the dragged host is already in it.
function dropTarget(host: Host, x: number, y: number) {
  const section = document.elementFromPoint(x, y)?.closest<HTMLElement>('#hosts .section')
  return section && section.dataset.category!.toLowerCase() !== (categories[host.id] ?? '').toLowerCase() ? section : undefined
}
function endDrag() {
  const moving = drag?.ghost
  drag = undefined
  if (!moving) return
  moving.remove()
  document.body.classList.remove('dragging')
  // The click that ends a drag must not open a terminal.
  dropped = true
  setTimeout(() => dropped = false)
  render()
}
addEventListener('pointermove', event => {
  if (!drag) return
  // The button was released somewhere this window could not see.
  if (!(event.buttons & 1)) return endDrag()
  if (!drag.ghost) {
    if (Math.hypot(event.clientX - drag.x, event.clientY - drag.y) < 6) return
    drag.ghost = span('ghost', drag.host.label)
    document.body.append(drag.ghost)
    document.body.classList.add('dragging')
    render()
  }
  drag.ghost.style.transform = `translate(${event.clientX + 12}px,${event.clientY + 12}px)`
  const list = $('#hosts')
  const box = list.getBoundingClientRect()
  if (event.clientY < box.top + 28) list.scrollTop -= 14
  else if (event.clientY > box.bottom - 28) list.scrollTop += 14
  drag.over?.classList.remove('over')
  drag.over = dropTarget(drag.host, event.clientX, event.clientY)
  drag.over?.classList.add('over')
})
addEventListener('pointerup', async event => {
  const host = drag?.ghost && drag.host
  const category = host ? dropTarget(host, event.clientX, event.clientY)?.dataset.category : undefined
  endDrag()
  if (!host || category === undefined) return
  try {
    await invoke('set_category', { id: host.id, category })
    $('#listNote').textContent = ''
    await refresh()
  } catch (error) { $('#listNote').textContent = String(error) }
})
addEventListener('pointercancel', endDrag)
addEventListener('keydown', event => { if (event.key === 'Escape') endDrag() })
addEventListener('click', event => {
  if (!dropped) return
  event.stopPropagation()
  event.preventDefault()
}, true)
search.oninput = render
vault.oncancel = event => event.preventDefault()
vault.showModal()
$('#unlock').onsubmit = async event => {
  event.preventDefault()
  const submit = $<HTMLButtonElement>('#unlock button')
  if (submit.disabled) return
  submit.disabled = true
  try {
    await invoke('unlock', { password: field('password').value })
    field('password').value = ''
    await refresh()
    vault.close()
    search.focus()
    void resume()
  } catch (error) { $('#vault [role=alert]').textContent = String(error) }
  finally { submit.disabled = false }
}

type Profile = { email: string; name: string; role: string; organization: string }
type Team = { fingerprint: string; conflict: boolean; hosts: Host[]; failed: number; outgoing: Record<string, number> }
const portal = $<HTMLDialogElement>('#portal')
let signedIn = false
function account(profile: Profile | null, note = 'Not signed in to a team account') {
  signedIn = !!profile
  $('#who').textContent = profile ? `${profile.name} · ${profile.role} · ${profile.organization}` : note
  $('#who').title = profile?.email ?? ''
  $('#signin').hidden = signedIn
  $('#signout').hidden = $('#sync').hidden = !signedIn
  $('#teamBox').hidden = !signedIn
  if (!signedIn) {
    team = []
    outgoing = {}
    $('#teamNote').textContent = ''
    $('#adopt').hidden = true
    render()
  }
}
account(null)
// Registers this device's key and loads the servers shared with the account. Sharing problems never affect personal hosts.
let syncing = false
async function sync(replace = false) {
  if (!signedIn || syncing) return
  syncing = true
  try {
    const result = await invoke<Team>('sync_team', { replace })
    if (!signedIn) return
    team = result.hosts
    outgoing = result.outgoing
    $('#adopt').hidden = !result.conflict
    $('#teamNote').textContent = result.conflict
      ? 'This account is set up for sharing on another device or vault.'
      : `Your device key: ${result.fingerprint}` + (result.failed ? `\n${result.failed} shared server(s) could not be verified and were hidden.` : '')
    render()
  } catch (error) {
    if (signedIn) $('#teamNote').textContent = String(error)
  } finally { syncing = false }
}
$('#sync').onclick = () => sync()
$('#adopt').onclick = async () => {
  if (await confirmAction('Use this device for sharing?', 'Servers already shared with your account stop working until they are shared with you again.', 'Use this device')) await sync(true)
}
$('#signin').onclick = () => {
  $('#portal [role=alert]').textContent = ''
  field('server').value = localStorage.getItem('server') ?? field('server').defaultValue
  field('email').value = localStorage.getItem('email') ?? ''
  portal.showModal()
}
$('#later').onclick = () => portal.close()
portal.onclose = () => { field('accountPassword').value = '' }
$('#login').onsubmit = async event => {
  event.preventDefault()
  const buttons = portal.querySelectorAll('button')
  buttons.forEach(b => b.disabled = true)
  portal.oncancel = e => e.preventDefault()
  const server = field('server').value.trim()
  const email = field('email').value.trim()
  try {
    account(await invoke<Profile>('sign_in', { server, email, password: field('accountPassword').value }))
    waiting = false
    localStorage.setItem('server', server)
    localStorage.setItem('email', email)
    portal.close()
    void sync()
  } catch (error) { $('#portal [role=alert]').textContent = String(error) }
  finally {
    buttons.forEach(b => b.disabled = false)
    portal.oncancel = null
  }
}
$('#signout').onclick = async () => {
  waiting = false
  try { await invoke('sign_out') } catch {}
  account(null)
}
// Unlocking the vault is enough to be signed in again: the device session is kept inside it.
// An unreachable server keeps the saved session and is tried again later; the vault works either way.
let waiting = false
async function resume() {
  if (signedIn || vault.open) return
  try {
    const profile = await invoke<Profile | null>('resume_account')
    waiting = false
    if (!profile || signedIn) return
    account(profile)
    void sync()
  } catch (error) {
    if (signedIn) return
    waiting = !String(error).startsWith('Session ended')
    account(null, waiting ? 'Team account offline. Retrying automatically.' : String(error))
  }
}
addEventListener('online', () => { if (waiting) void resume() })
setInterval(() => { if (waiting) void resume() }, 30000)
// A failed check (offline, server down) keeps the session; only a server rejection ends it.
setInterval(async () => {
  if (!signedIn) return
  try {
    const profile = await invoke<Profile | null>('account_status')
    if (signedIn) account(profile, 'Session expired. Sign in again.')
    void sync()
  } catch {}
}, 300000)

let editing: Host | undefined
const kind = $<HTMLSelectElement>('#kind')
function credentials() {
  const key = kind.value === 'key'
  const required = editing?.kind !== kind.value
  $('#keep').hidden = required
  $('#pwLabel').hidden = key
  $('#keyFields').hidden = !key
  field('key').required = required && key
  field('secret').required = required && !key
  field('passphrase').disabled = !required && !field('key').value
}
kind.onchange = field('key').oninput = credentials
function edit(h?: Host) {
  editing = h
  $('#editor h2').textContent = h ? 'Edit host' : 'Add host'
  $('#editor [role=alert]').textContent = ''
  $('#delete').hidden = !h
  const sent = h ? outgoing[h.id] ?? 0 : 0
  $('#shareOpen').hidden = !h || !signedIn
  $('#shareOpen').textContent = sent ? `Shared (${sent})…` : 'Share…'
  for (const name of ['label','host','username','tags'] as const) field(name).value = h?.[name] ?? ''
  field('category').value = h ? categories[h.id] ?? '' : ''
  field('port').value = String(h?.port ?? 22)
  kind.value = h?.kind ?? 'password'
  credentials()
  editor.showModal()
}
$('#add').onclick = $('#first').onclick = () => edit()
$('#cancel').onclick = () => editor.close()
editor.onclose = () => $<HTMLFormElement>('#save').reset()
async function update(command: string, args: Record<string, unknown>) {
  const buttons = editor.querySelectorAll('button')
  buttons.forEach(b => b.disabled = true)
  editor.oncancel = e => e.preventDefault()
  try {
    await invoke(command, args)
    search.value = ''
    await refresh()
    editor.close()
  } catch (error) { $('#editor [role=alert]').textContent = String(error) }
  finally {
    buttons.forEach(b => b.disabled = false)
    editor.oncancel = null
  }
}
$('#delete').onclick = async () => {
  const h = editing
  if (!h) return
  const sent = outgoing[h.id] ?? 0
  const also = sent ? `\n\nIt is shared with ${sent} account${sent > 1 ? 's' : ''}. Deleting it also stops sharing it. They may already hold the credential, so change the password or key on the server as well.` : ''
  if (!await confirmAction('Delete host?', `Remove ${h.label} and its saved credentials?${also}`, 'Delete')) return
  if (sent) {
    // The vault must stay usable when the account server is not: a failed withdrawal does not block the deletion.
    try {
      await invoke('stop_sharing', { id: h.id })
      delete outgoing[h.id]
    } catch (error) {
      if (!await confirmAction('Could not stop sharing', `${error}\n\nDelete ${h.label} anyway? It stays shared until you remove it under "Akses server" in the account portal.`, 'Delete')) return
    }
  }
  await update('delete_host', { id: h.id })
}
const details = $<HTMLDialogElement>('#details')
let grouping: Host | undefined
function group(h: Host) {
  grouping = h
  $('#details h2').textContent = h.label
  $('#details [role=alert]').textContent = ''
  $('#origin').textContent = `${address(h)}\nShared by ${h.sender} · device key ${h.fingerprint}`
  field('sharedCategory').value = categories[h.id] ?? ''
  details.showModal()
}
$('#detailsCancel').onclick = () => details.close()
$('#group').onsubmit = async event => {
  event.preventDefault()
  if (!grouping) return
  try {
    await invoke('set_category', { id: grouping.id, category: existing(names(grouping.id), field('sharedCategory').value) })
    await refresh()
    details.close()
  } catch (error) { $('#details [role=alert]').textContent = String(error) }
}
type Target = { id: string; name: string; email: string; key: string | null; fingerprint: string | null; selected: boolean }
const sharing = $<HTMLDialogElement>('#sharing')
let offer: { host: Host; base: number; accounts: Target[] } | undefined
async function share(h: Host) {
  const alert = $('#sharing [role=alert]')
  const people = $('#people')
  offer = undefined
  alert.textContent = ''
  $('#sharing h2').textContent = `Share ${h.label}`
  people.textContent = 'Loading accounts…'
  sharing.showModal()
  try {
    const result = await invoke<{ base: number; accounts: Target[] }>('share_targets', { id: h.id })
    if (!sharing.open || offer) return
    offer = { host: h, ...result }
    people.replaceChildren()
    for (const a of result.accounts) {
      const row = document.createElement('label')
      row.className = 'pick'
      const box = document.createElement('input')
      box.type = 'checkbox'
      box.value = a.id
      box.disabled = !a.key
      box.checked = a.selected && !!a.key
      const text = document.createElement('span')
      text.textContent = `${a.name} · ${a.email}`
      const detail = document.createElement('span')
      detail.className = 'detail'
      detail.textContent = a.fingerprint ? `Device key ${a.fingerprint}` : 'Has not signed in on the desktop app yet'
      text.append(detail)
      row.append(box, text)
      people.append(row)
    }
    if (!result.accounts.length) people.textContent = 'There are no other accounts in this organization yet.'
  } catch (error) {
    people.replaceChildren()
    alert.textContent = String(error)
  }
}
$('#shareOpen').onclick = () => {
  const h = editing
  if (!h) return
  editor.close()
  void share(h)
}
$('#shareCancel').onclick = () => sharing.close()
$('#share').onsubmit = async event => {
  event.preventDefault()
  if (!offer) return
  const chosen = new Set([...$('#people').querySelectorAll<HTMLInputElement>('input:checked')].map(i => i.value))
  const picks = offer.accounts.filter(a => a.key && chosen.has(a.id)).map(a => ({ account: a.id, key: a.key }))
  const buttons = sharing.querySelectorAll('button')
  buttons.forEach(b => b.disabled = true)
  sharing.oncancel = e => e.preventDefault()
  try {
    await invoke('share_host', { id: offer.host.id, base: offer.base, picks })
    sharing.close()
    void sync()
  } catch (error) { $('#sharing [role=alert]').textContent = String(error) }
  finally {
    buttons.forEach(b => b.disabled = false)
    sharing.oncancel = null
  }
}
$('#save').onsubmit = event => {
  event.preventDefault()
  const entry: Host = {
    id: editing?.id ?? '', label: field('label').value.trim(), host: field('host').value.trim(),
    username: field('username').value.trim(), port: field('port').valueAsNumber,
    kind: kind.value === 'key' ? 'key' : 'password', tags: field('tags').value.trim()
  }
  const key = entry.kind === 'key'
  const secret = field(key ? 'key' : 'secret').value
  void update('save_host', { entry, secret, passphrase: key && secret ? field('passphrase').value : '', category: existing(names(editing?.id), field('category').value) })
}
combo(field('category'), () => names())
combo(field('sharedCategory'), () => names())

type Tab = { node: HTMLElement; pane: HTMLElement; term: Terminal; fit: FitAddon; host: Host; session: string; state: 'Connecting' | 'Connected' | 'Closed'; note: string; marks: IMarker[] }
const tabs = new Set<Tab>()
let active: Tab | undefined
function status(t: Tab) {
  t.node.dataset.state = t.state
  if (active !== t) return
  const text = `${t.state} · ${address(t.host)} · ${t.term.cols} × ${t.term.rows} ${t.note}`
  $('#status').textContent = $('#status').title = text
  field('reconnect').hidden = t.state !== 'Closed'
  field('disconnect').disabled = field('paste').disabled = t.state !== 'Connected'
}
function activate(next?: Tab) {
  active = next
  closeMenu()
  $('#empty').hidden = !!next
  $('footer').hidden = !next
  for (const t of tabs) {
    t.pane.hidden = next !== t
    t.node.classList.toggle('active', next === t)
  }
  if (next) {
    next.node.scrollIntoView({ block: 'nearest', inline: 'nearest' })
    next.fit.fit()
    next.term.focus()
    status(next)
  }
}
new ResizeObserver(() => active?.fit.fit()).observe($('#panes'))
function report(t: Tab, error: unknown) {
  t.note = String(error)
  status(t)
}
function end(t: Tab, reason: string) {
  if (!tabs.has(t) || t.state === 'Closed') return
  t.state = 'Closed'
  report(t, reason)
  t.term.writeln('\r\n[Disconnected] ' + reason.replace(/[\x00-\x1f\x7f-\x9f]/g, ' '))
}
async function disconnect(t: Tab) {
  if (t.state !== 'Connected') return true
  try {
    await invoke('disconnect', { session: t.session })
    end(t, '')
    return true
  } catch (error) { report(t, error); return false }
}
async function close(t: Tab) {
  if (!await disconnect(t)) return
  tabs.delete(t)
  t.term.dispose()
  t.pane.remove()
  t.node.remove()
  if (active === t) activate([...tabs].at(-1))
}
function send(t: Tab, command: 'input' | 'resize', args: object) {
  if (t.state === 'Connected') invoke(command, {session: t.session, ...args}).catch(e => report(t, e))
}
async function connect(t: Tab, trust = ''): Promise<void> {
  const {term, host, session} = t
  const events = new Channel<Output>()
  events.onmessage = event => {
    if (!tabs.has(t)) return
    if (event.type === 'closed') end(t, event.data || '')
    else term.write(Uint8Array.from(atob(event.data), c => c.charCodeAt(0)))
  }
  const {cols, rows} = term
  try {
    await invoke('connect', {id: host.id, session, shared: host.sender !== undefined, cols, rows, trust, events})
    if (!tabs.has(t)) { await invoke('disconnect', {session}); return }
    if (t.state === 'Closed') return
    t.state = 'Connected'
    status(t)
    if (cols !== term.cols || rows !== term.rows) send(t, 'resize', {cols: term.cols, rows: term.rows})
  } catch (error) {
    if (!tabs.has(t)) return
    const message = String(error)
    if (!trust && message.startsWith('TRUST:') && message.length > 6) {
      const fingerprint = message.slice(6)
      const accepted = await confirmAction('Verify host key', `Unknown host: ${host.host}:${host.port}\n\n${fingerprint}\n\nVerify this fingerprint with the administrator over a separate channel before trusting it.`, 'Trust and connect')
      if (accepted && tabs.has(t)) return connect(t, fingerprint)
      end(t, 'Host not trusted')
    } else end(t, message)
  }
}
// The app's own clipboard access first: a WebView asks for confirmation on every paste.
async function clipboard(t: Tab, copy: boolean) {
  try {
    if (copy) {
      if (!t.term.hasSelection()) return report(t, 'Select text to copy')
      const text = t.term.getSelection()
      try { await invoke('clipboard_write', { text }) } catch { await navigator.clipboard.writeText(text) }
    } else {
      let text: string
      try { text = await invoke<string>('clipboard_read') } catch { text = await navigator.clipboard.readText() }
      if (active === t && t.state === 'Connected') t.term.paste(text)
    }
    if (active !== t) return
    t.term.focus()
    report(t, copy ? 'Copied' : '')
    if (copy) setTimeout(() => { if (t.note === 'Copied') report(t, '') }, 1500)
  } catch { report(t, 'Clipboard unavailable. Use the system Copy or Paste shortcut.') }
}
// Remembers the line where a command was entered, so its output can be picked as one block.
function mark(t: Tab) {
  const buffer = t.term.buffer.active
  if (t.state !== 'Connected' || buffer.type !== 'normal') return
  let offset = 0
  while (buffer.getLine(buffer.baseY + buffer.cursorY + offset)?.isWrapped) offset--
  t.marks = t.marks.filter(m => m.line >= 0)
  if (t.marks.at(-1)?.line === buffer.baseY + buffer.cursorY + offset) return
  t.marks.push(t.term.registerMarker(offset))
  if (t.marks.length > 500) t.marks.shift()!.dispose()
}
function blockAt(t: Tab, y: number) {
  const buffer = t.term.buffer.active
  if (buffer.type !== 'normal') return undefined
  const screen = t.pane.querySelector('.xterm-screen')!.getBoundingClientRect()
  const row = Math.floor((y - screen.top) / (screen.height / t.term.rows))
  const line = buffer.viewportY + Math.min(Math.max(row, 0), t.term.rows - 1)
  return block(t.marks.map(m => m.line), line, buffer.baseY + buffer.cursorY)
}
const termMenu = $('#termMenu')
let copyOnSelect = localStorage.getItem('copyOnSelect') === '1'
function closeMenu() { termMenu.hidden = true }
// Right-click menu of a terminal. With nothing selected it first selects the command block under the pointer.
function openMenu(t: Tab, event: MouseEvent) {
  event.preventDefault()
  const found = blockAt(t, event.clientY)
  const pick = () => { if (found) t.term.selectLines(found.start, found.end) }
  if (!t.term.hasSelection()) pick()
  const item = (label: string, enabled: boolean, action: () => void) => {
    const node = document.createElement('div')
    node.setAttribute('role', 'menuitem')
    node.ariaDisabled = String(!enabled)
    node.textContent = label
    node.onclick = () => {
      if (!enabled) return
      closeMenu()
      action()
      t.term.focus()
    }
    return node
  }
  termMenu.replaceChildren(
    item('Copy', t.term.hasSelection(), () => void clipboard(t, true)),
    item('Copy command block', !!found, () => { pick(); void clipboard(t, true) }),
    item('Paste', t.state === 'Connected', () => void clipboard(t, false)),
    item('Select all', true, () => t.term.selectAll()),
    item(`${copyOnSelect ? '✓ ' : ''}Copy on select`, true, () => {
      copyOnSelect = !copyOnSelect
      localStorage.setItem('copyOnSelect', copyOnSelect ? '1' : '0')
    })
  )
  termMenu.hidden = false
  const box = termMenu.getBoundingClientRect()
  termMenu.style.left = `${Math.max(4, Math.min(event.clientX, innerWidth - box.width - 4))}px`
  termMenu.style.top = `${Math.max(4, Math.min(event.clientY, innerHeight - box.height - 4))}px`
}
// Keeps the focus and the selection in the terminal while the menu is used.
termMenu.onmousedown = event => event.preventDefault()
termMenu.oncontextmenu = event => event.preventDefault()
addEventListener('pointerdown', event => { if (!termMenu.contains(event.target as Node)) closeMenu() }, true)
addEventListener('keydown', event => { if (event.key === 'Escape') closeMenu() })
addEventListener('resize', closeMenu)
addEventListener('blur', closeMenu)
$('#copy').onmousedown = e => e.preventDefault()
$('#copy').onclick = () => active && clipboard(active, true)
$('#paste').onclick = () => active && clipboard(active, false)
$('#reconnect').onclick = async () => {
  const previous = active
  if (!previous || previous.state !== 'Closed') return
  try {
    await refresh()
    if (active !== previous || previous.state !== 'Closed') return
    const current = (previous.host.sender === undefined ? hosts : team).find(h => h.id === previous.host.id)
    if (!current) return report(previous, previous.host.sender === undefined ? 'Host no longer exists' : 'Shared server is no longer available. Sign in again or ask the person who shared it.')
    openTab(current)
    await close(previous)
  } catch (error) { report(previous, error) }
}
$('#disconnect').onclick = () => active && disconnect(active)
function openTab(host: Host) {
  const node = document.createElement('div')
  const pane = document.createElement('div')
  node.className = 'tab'
  pane.className = 'pane'
  const term = new Terminal({fontFamily: 'Menlo, Consolas, monospace', fontSize: 14, cursorBlink: true, rightClickSelectsWord: false, theme: {background: '#0b1017', foreground: '#d9e3ee', cursor: '#62debf'}})
  const fit = new FitAddon()
  const t: Tab = { node, pane, host, term, fit, session: crypto.randomUUID(), state: 'Connecting', note: '', marks: [] }
  tabs.add(t)
  node.append(button(host.label, address(host), () => activate(t)), button('×', 'Close session', () => close(t)))
  $('#tabs').append(node)
  $('#panes').append(pane)
  term.loadAddon(fit)
  term.open(pane)
  term.onData(data => {
    if (data.includes('\r')) mark(t)
    send(t, 'input', {data})
  })
  term.onSelectionChange(() => { if (copyOnSelect && term.hasSelection()) void clipboard(t, true) })
  pane.oncontextmenu = event => openMenu(t, event)
  term.onResize(size => { send(t, 'resize', size); status(t) })
  term.attachCustomKeyEventHandler(e => {
    if (!e.ctrlKey || !e.shiftKey || !['KeyC','KeyV'].includes(e.code)) return true
    if (e.type === 'keydown') { e.preventDefault(); void clipboard(t, e.code === 'KeyC') }
    return false
  })
  activate(t)
  void connect(t)
}
