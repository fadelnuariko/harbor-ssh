import { invoke, Channel } from '@tauri-apps/api/core'
import { Terminal } from '@xterm/xterm'
import { FitAddon } from '@xterm/addon-fit'
import './style.css'
import '@xterm/xterm/css/xterm.css'
import { fuzzy } from './fuzzy'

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
async function refresh() {
  hosts = await invoke<Host[]>('list_hosts', {})
  render()
}
function rows(list: HTMLElement, items: Host[], empty: string) {
  list.replaceChildren()
  for (const h of items) {
    if (!fuzzy(search.value, `${h.label} ${address(h)} ${h.tags}`)) continue
    const row = document.createElement('div')
    row.className = 'row'
    const from = h.sender === undefined ? '' : `\nShared by ${h.sender} · device key ${h.fingerprint}`
    const open = button('', `Connect to ${address(h)}${from}`, () => openTab(h))
    const label = document.createElement('span')
    label.textContent = h.label
    const detail = document.createElement('span')
    detail.className = 'detail'
    detail.textContent = address(h)
    open.append(label, detail)
    row.append(open)
    if (h.sender === undefined) row.append(button('•••', `Edit ${h.label}`, () => edit(h)))
    list.append(row)
  }
  if (!list.childElementCount) list.textContent = items.length ? 'No matching hosts' : empty
}
function render() {
  rows($('#hosts'), hosts, 'No saved hosts')
  rows($('#team'), team, 'Nothing shared with you yet')
}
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
  } catch (error) { $('#vault [role=alert]').textContent = String(error) }
  finally { submit.disabled = false }
}

type Profile = { email: string; name: string; role: string; organization: string }
type Team = { fingerprint: string; conflict: boolean; hosts: Host[]; failed: number }
const portal = $<HTMLDialogElement>('#portal')
let signedIn = false
let manager = false
function account(profile: Profile | null, note = 'Not signed in to a team account') {
  signedIn = !!profile
  manager = !!profile && profile.role !== 'member'
  $('#who').textContent = profile ? `${profile.name} · ${profile.role} · ${profile.organization}` : note
  $('#who').title = profile?.email ?? ''
  $('#signin').hidden = signedIn
  $('#signout').hidden = !signedIn
  $('#teamBox').hidden = !signedIn
  if (!signedIn) {
    team = []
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
  if (await confirmAction('Use this device for sharing?', 'Servers already shared with your account stop working until an admin shares them again.', 'Use this device')) await sync(true)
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
  await invoke('sign_out')
  account(null)
}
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
  $('#shareOpen').hidden = !h || !manager
  for (const name of ['label','host','username','tags'] as const) field(name).value = h?.[name] ?? ''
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
  if (editing && await confirmAction('Delete host?', `Remove ${editing.label} and its saved credentials?`, 'Delete')) {
    await update('delete_host', { id: editing.id })
  }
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
    if (!result.accounts.length) people.textContent = 'No other accounts yet. Invite them from the account portal.'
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
  void update('save_host', { entry, secret, passphrase: key && secret ? field('passphrase').value : '' })
}

type Tab = { node: HTMLElement; pane: HTMLElement; term: Terminal; fit: FitAddon; host: Host; session: string; state: 'Connecting' | 'Connected' | 'Closed'; note: string }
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
async function clipboard(t: Tab, copy: boolean) {
  try {
    if (copy) {
      if (!t.term.hasSelection()) return report(t, 'Select text to copy')
      await navigator.clipboard.writeText(t.term.getSelection())
    } else {
      const text = await navigator.clipboard.readText()
      if (active === t && t.state === 'Connected') t.term.paste(text)
    }
    if (active === t) { t.term.focus(); report(t, '') }
  } catch { report(t, 'Clipboard unavailable. Use the system Copy or Paste shortcut.') }
}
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
    if (!current) return report(previous, previous.host.sender === undefined ? 'Host no longer exists' : 'Shared server is no longer available. Sign in again or ask an admin.')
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
  const term = new Terminal({fontFamily: 'Menlo, Consolas, monospace', fontSize: 14, cursorBlink: true, theme: {background: '#0b1017', foreground: '#d9e3ee', cursor: '#62debf'}})
  const fit = new FitAddon()
  const t: Tab = { node, pane, host, term, fit, session: crypto.randomUUID(), state: 'Connecting', note: '' }
  tabs.add(t)
  node.append(button(host.label, address(host), () => activate(t)), button('×', 'Close session', () => close(t)))
  $('#tabs').append(node)
  $('#panes').append(pane)
  term.loadAddon(fit)
  term.open(pane)
  term.onData(data => send(t, 'input', {data}))
  term.onResize(size => { send(t, 'resize', size); status(t) })
  term.attachCustomKeyEventHandler(e => {
    if (!e.ctrlKey || !e.shiftKey || !['KeyC','KeyV'].includes(e.code)) return true
    if (e.type === 'keydown') { e.preventDefault(); void clipboard(t, e.code === 'KeyC') }
    return false
  })
  activate(t)
  void connect(t)
}
