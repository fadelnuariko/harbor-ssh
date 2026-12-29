"use strict";
const $ = id => document.getElementById(id);
const fragment = location.hash;
if (fragment) history.replaceState(null, "", location.pathname);
const joinCode = new URLSearchParams(fragment.slice(1).replaceAll("+", "%2B")).get("join");
let token = "", mode, me, busy = false;
const roles = {owner: "Pemilik", admin: "Admin", member: "Anggota"};

async function api(path, data) {
  const headers = {};
  if (token) headers.Authorization = `Bearer ${token}`;
  if (data) headers["Content-Type"] = "application/json";
  const response = await fetch(`/api/${path}`, {
    method: data ? "POST" : "GET", headers, body: JSON.stringify(data), cache: "no-store", redirect: "error"
  });
  const text = await response.text();
  let result;
  try { result = JSON.parse(text); } catch { result = text; }
  if (response.status === 401 && token && path !== "password") {
    signOut();
    throw Error("Sesi berakhir. Silakan masuk kembali.");
  }
  if (!response.ok) throw Error(result?.error || text || "Permintaan gagal.");
  return result;
}

async function run(task) {
  if (busy) return;
  busy = true;
  $("notice").textContent = "Memproses…";
  try {
    $("notice").textContent = await task() || "";
  } catch (error) {
    $("notice").textContent = error instanceof TypeError ? "Tidak dapat terhubung ke server." : error.message;
  } finally { busy = false; }
}

function showAuth(next) {
  mode = next;
  const login = mode === "login", setup = mode === "setup";
  $("access").hidden = false;
  $("dashboard").hidden = $("logout").hidden = true;
  $("auth").reset();
  $("codeRow").hidden = $("code").disabled = login;
  $("orgRow").hidden = $("org").disabled = !setup;
  $("nameRow").hidden = $("name").disabled = login;
  $("codeLabel").textContent = setup ? "Kode penyiapan" : "Kode undangan";
  $("secret").autocomplete = login ? "current-password" : "new-password";
  $("secret").minLength = login ? 1 : 12;
  $("secret").placeholder = login ? "" : "Minimal 12 karakter";
  $("title").textContent = setup ? "Siapkan organisasi" : login ? "Masuk" : "Gabung ke tim";
  $("hint").textContent = setup ? "Buat akun pemilik pertama." : login ? "Gunakan akun Harbor SSH Anda." : "Gunakan email yang menerima undangan.";
  $("submitAuth").textContent = setup ? "Buat organisasi" : login ? "Masuk" : "Terima undangan";
  $("switchMode").hidden = setup;
  $("switchMode").textContent = login ? "Punya kode undangan? Gabung" : "Sudah punya akun? Masuk";
}

$("switchMode").onclick = () => {
  if (!busy) { $("notice").textContent = ""; showAuth(mode === "login" ? "join" : "login"); }
};
const values = id => Object.fromEntries(new FormData($(id)));
$("auth").onsubmit = event => {
  event.preventDefault();
  return run(async () => {
    const created = mode !== "login";
    token = (await api(mode, values("auth"))).token;
    try { me = await api("me"); } catch (error) { token = ""; throw error; }
    $("auth").reset();
    $("origin").textContent = location.origin;
    $("access").hidden = true;
    $("dashboard").hidden = $("logout").hidden = false;
    $("organization").textContent = me.organization;
    $("person").textContent = me.name;
    $("identity").textContent = `${me.email} · ${roles[me.role]}`;
    $("management").hidden = !["admin", "owner"].includes(me.role);
    await refresh();
    if (created) return "Akun berhasil dibuat dan Anda sudah masuk.";
  });
};

function signOut() {
  token = "";
  me = null;
  clearLink();
  $("members").replaceChildren();
  $("invites").replaceChildren();
  $("servers").replaceChildren();
  $("invite").reset();
  $("password").reset();
  $("security").open = false;
  for (const id of ["person", "identity", "organization"]) $(id).textContent = "";
  showAuth("login");
}
$("logout").onclick = () => run(async () => {
  try { await api("logout", {}); } finally { signOut(); }
});
$("retry").onclick = () => run(async () => {
  $("retry").hidden = true;
  try {
    const {configured} = await api("status");
    showAuth(!configured ? "setup" : joinCode ? "join" : "login");
    if (configured && joinCode) $("code").value = joinCode;
  } catch (error) { $("retry").hidden = false; throw error; }
});
function element(tag, text = "", className = "") {
  const node = document.createElement(tag);
  node.textContent = text;
  node.className = className;
  return node;
}
function button(text, action, danger = false) {
  const node = element("button", text, danger ? "danger" : "quiet");
  node.onclick = () => run(action);
  return node;
}
function row(title, subtitle) {
  const line = element("div", "", "row entry");
  const info = element("div", "", "info");
  info.append(element("strong", title), element("p", subtitle));
  line.append(info);
  return line;
}
function memberRow(person) {
  const {id, name, email, role, active} = person;
  const line = row(name, email);
  line.append(element("span", active ? "Aktif" : "Ditangguhkan", active ? "active" : "paused"));
  const owner = me.role === "owner";
  const editable = id !== me.id && role !== "owner" && (owner || role === "member");
  async function change(newRole, enabled, action) {
    if (!confirm(`${action}: ${email}?`)) return;
    await api("member", {id, role: newRole, active: enabled});
    await loadMembers();
    await loadServers();
    return "Akun diperbarui.";
  }
  if (editable && owner) {
    const select = element("select");
    select.ariaLabel = `Peran ${email}`;
    for (const key of ["member", "admin"]) {
      const option = element("option", roles[key]);
      option.value = key;
      select.append(option);
    }
    select.value = role;
    select.onchange = () => {
      const next = select.value;
      select.value = role;
      return run(() => change(next, active, `Ubah peran menjadi ${roles[next]}`));
    };
    line.append(select);
  } else line.append(element("span", roles[role]));
  if (editable) {
    const action = active ? "Tangguhkan" : "Aktifkan";
    line.append(button(action, () => change(role, !active, action), active));
  }
  return line;
}
async function loadMembers() {
  const members = await api("members");
  $("members").replaceChildren(...members.map(memberRow));
}
async function loadInvites() {
  const invites = await api("invites");
  $("invites").replaceChildren(...invites.map(({id, email, expires}) => {
    const date = new Date(expires * 1000).toLocaleString("id-ID", {dateStyle: "medium", timeStyle: "short"});
    const line = row(email, `Kedaluwarsa: ${date}`);
    line.append(button("Cabut", async () => {
      if (!confirm(`Cabut undangan untuk ${email}?`)) return;
      await api("revoke", {id});
      clearLink();
      await loadInvites();
      return "Undangan dicabut.";
    }, true));
    return line;
  }));
  if (!invites.length) $("invites").append(element("p", "Belum ada undangan aktif."));
}
async function loadServers() {
  const servers = await api("access");
  const lines = [];
  for (const server of servers) {
    const count = `${server.accounts.length} akun`;
    const head = row(server.label, `Dibagikan oleh ${server.sender.name} · ${count}`);
    head.append(button("Cabut semua", async () => {
      if (!confirm(`Cabut akses ${server.label} dari semua akun?`)) return;
      await api("unshare", {id: server.id});
      await loadServers();
      return "Akses dicabut. Ganti kata sandi atau kunci di server tersebut.";
    }, true));
    lines.push(head);
    for (const person of server.accounts) {
      const line = row(person.name, person.email);
      line.classList.add("nested");
      line.append(button("Cabut", async () => {
        if (!confirm(`Cabut akses ${server.label} dari ${person.email}?`)) return;
        await api("unshare", {id: server.id, account: person.id});
        await loadServers();
        return "Akses dicabut. Ganti kata sandi atau kunci di server tersebut.";
      }, true));
      lines.push(line);
    }
  }
  $("servers").replaceChildren(...lines);
  if (!servers.length) $("servers").append(element("p", $("management").hidden ? "Anda belum membagikan server." : "Belum ada server yang dibagikan."));
}
async function refresh() {
  if (!$("management").hidden) {
    await loadMembers();
    await loadInvites();
  }
  await loadServers();
}
$("refresh").onclick = () => run(refresh);
$("refreshServers").onclick = () => run(loadServers);
function clearLink() {
  $("share").hidden = true;
  $("link").value = "";
}
$("invite").onsubmit = event => {
  event.preventDefault();
  return run(async () => {
    const {code} = await api("invite", values("invite"));
    $("link").value = `${location.origin}/#join=${encodeURIComponent(code)}`;
    $("share").hidden = false;
    $("invite").reset();
    await loadInvites();
    return "Undangan dibuat. Kirim tautan secara manual.";
  });
};
$("copy").onclick = () => run(async () => {
  $("link").select();
  try { await navigator.clipboard.writeText($("link").value); }
  catch { return "Salin tautan yang dipilih secara manual."; }
  return "Tautan disalin.";
});
$("password").onsubmit = event => {
  event.preventDefault();
  return run(async () => {
    await api("password", values("password"));
    signOut();
    return "Kata sandi diubah. Silakan masuk kembali.";
  });
};
$("retry").onclick();
