<script lang="ts">
  import DefaultTasks from '../lib/components/DefaultTasks.svelte'
  import ForgeAccounts from '../lib/components/ForgeAccounts.svelte'
  import RemoteProjects from '../lib/components/RemoteProjects.svelte'
  import { api, ApiError } from '../lib/api/client'
  import type { ApiToken } from '../lib/api/types/ApiToken'
  import type { Backup } from '../lib/api/types/Backup'
  import type { DayTemplate } from '../lib/api/types/DayTemplate'
  import type { TemplateBlock } from '../lib/api/types/TemplateBlock'
  import type { Me } from '../lib/api/types/Me'
  import type { CalendarAccountView } from '../lib/api/types/CalendarAccountView'
  import type { DigestPreview } from '../lib/api/types/DigestPreview'
  import type { UserSummary } from '../lib/api/types/UserSummary'
  import Icon from '../lib/components/Icon.svelte'
  import PlaceSwitcher from '../lib/components/PlaceSwitcher.svelte'
  import { android, desktop, invoke, type DesktopStatus } from '../lib/desktop'
  import { disablePush, enablePush, pushBlocker, pushEnabled } from '../lib/pwa'
  import { REALISTIC_PREF, store } from '../lib/store.svelte'
  import { toast } from '../lib/toast.svelte'
  import { MAX_PRESETS, parsePresets, SUGGESTIONS } from '../lib/tracking'
  import type { MetricDefinition } from '../lib/api/types/MetricDefinition'
  import { ui } from '../lib/ui.svelte'

  let { onlogout }: { onlogout: () => void } = $props()

  // Desktop app (D-78): start at login.
  let autostart = $state(false)
  let localOnly = $state(false)
  let localPw = $state('')
  if (desktop && !android) {
    invoke<boolean>('plugin:autostart|is_enabled').then((v) => (autostart = v)).catch(() => {})
    invoke<DesktopStatus>('status').then((s) => (localOnly = s.mode === 'local')).catch(() => {})
  }
  async function setAutostart(on: boolean) {
    try {
      await invoke(on ? 'plugin:autostart|enable' : 'plugin:autostart|disable')
      autostart = on
    } catch (e) {
      toast(`Couldn't change it: ${e}`, 'error')
    }
  }

  const me = $derived(store.me!)
  const zones: string[] = (Intl as unknown as { supportedValuesOf?: (k: string) => string[] }).supportedValuesOf?.('timeZone') ?? []

  const locales = ['', 'en-GB', 'en-US', 'et-EE', 'fi-FI', 'sv-SE', 'de-DE', 'nl-NL', 'fr-FR', 'es-ES', 'it-IT', 'pl-PL', 'lv-LV', 'lt-LT', 'ru-RU']
  const localeName = (l: string) => {
    if (!l) return 'Browser default'
    try {
      return `${new Intl.DisplayNames([l], { type: 'language' }).of(l)} (${l})`
    } catch {
      return l
    }
  }
  const sample = $derived(
    new Date().toLocaleDateString(me.locale || undefined, { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' }),
  )
  let newPlace = $state('')
  let newGroup = $state('')
  let people = $state<UserSummary[]>([])
  async function loadPeople() {
    if (!people.length) people = await store.directory().catch(() => [])
  }
  const canLocate = typeof window !== 'undefined' && window.isSecureContext && 'geolocation' in navigator
  function locate(id: string) {
    navigator.geolocation.getCurrentPosition(
      (pos) => {
        store.updatePlace(id, { lat: pos.coords.latitude, lon: pos.coords.longitude })
        toast('Location saved')
      },
      () => toast('Could not get your location', 'error'),
      { enableHighAccuracy: true, timeout: 20_000 },
    )
  }
  // Backups (admins)
  let backups = $state<Backup[]>([])
  let backingUp = $state(false)
  $effect(() => {
    if (store.me?.is_admin) api.get<Backup[]>('/admin/backups').then((b) => (backups = b)).catch(() => {})
  })
  async function backupNow() {
    backingUp = true
    try {
      await api.post('/admin/backups')
      backups = await api.get<Backup[]>('/admin/backups')
      toast('Backup saved')
    } catch (e) {
      err(e)
    } finally {
      backingUp = false
    }
  }
  const mb = (n: number) => (n < 1e6 ? `${Math.round(n / 1024)} KB` : `${(n / 1e6).toFixed(1)} MB`)

  // Notifications
  const KINDS = [
    ['planning', 'Planning reminders'],
    ['ready', 'A waiting task is ready, or it is time to check back'],
    ['focus', 'Focus timer: interval over'],
    ['conflict', 'Overlaps with your calendar'],
    ['metric', 'Tracking reminders'],
  ] as const
  let pushOn = $state(false)
  let pushBusy = $state(false)
  const blocker = pushBlocker()
  $effect(() => {
    pushEnabled().then((v) => (pushOn = v)).catch(() => {})
  })
  async function togglePush() {
    pushBusy = true
    try {
      if (pushOn) await disablePush()
      else await enablePush()
      pushOn = await pushEnabled()
      toast(pushOn ? 'Notifications are on for this device' : 'Notifications are off for this device')
    } catch (e) {
      toast(e instanceof Error ? e.message : 'Could not change notifications', 'error')
    } finally {
      pushBusy = false
    }
  }
  async function testPush() {
    try {
      const r = await api.post<{ devices: number; ntfy: boolean }>('/push/test')
      toast(r.devices || r.ntfy ? `Test sent to ${r.devices} device${r.devices === 1 ? '' : 's'}${r.ntfy ? ' and ntfy' : ''}` : 'No device has notifications on yet')
    } catch (e) {
      err(e)
    }
  }
  function toggleKind(kind: string, on: boolean) {
    const off = new Set(me.notify_off)
    if (on) off.delete(kind)
    else off.add(kind)
    store.updateMe({ notify_off: [...off] })
  }

  // Tracking
  let nm = $state({ name: '', kind: 'number', unit: '', emoji: '', presets: '' })
  function addMetric(e: Event) {
    e.preventDefault()
    if (!nm.name.trim()) return
    const presets = nm.kind === 'number' ? parsePresets(nm.presets) : []
    // Quick amounts add up through the day (like water), so they sum.
    store.createMetric({ name: nm.name.trim(), kind: nm.kind, unit: nm.unit.trim(), emoji: nm.emoji.trim(), presets, ...(presets.length ? { aggregate: 'sum' } : {}) })
    nm = { name: '', kind: 'number', unit: '', emoji: '', presets: '' }
  }
  const tracked = $derived(new Set(store.metricList(true).map((m) => m.name.toLowerCase())))
  const suggestions = $derived(SUGGESTIONS.filter((s) => !tracked.has(s.name.toLowerCase())))
  function setPresets(m: MetricDefinition, text: string) {
    const presets = parsePresets(text)
    if (presets.join() !== m.presets.join()) store.updateMetric(m.id, { presets })
  }
  async function importCsv(metricId: string, file: File | undefined) {
    if (!file) return
    try {
      const text = await file.text()
      const r = await api.post<{ imported: number }>(`/metrics/${metricId}/import`, { text })
      toast(`Imported ${r.imported} values`)
      await store.sync()
    } catch (e) {
      err(e)
    }
  }

  // Day templates
  const WEEKDAYS = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun']
  function newTemplate() {
    store.createTemplate(store.dayTemplates.size ? 'New template' : 'Workday', store.dayTemplates.size ? [] : [1, 2, 3, 4, 5], [
      { title: 'Deep work', start: '09:00', end: '12:00', energy: 'hard', items: [] },
      { title: 'Admin and errands', start: '13:00', end: '15:00', energy: 'easy', items: [] },
    ])
  }
  function setBlocks(t: DayTemplate, i: number, patch: Partial<TemplateBlock> | null) {
    const blocks =
      patch === null ? t.blocks.filter((_, j) => j !== i) : t.blocks.map((b, j) => (j === i ? { ...b, ...patch } : b))
    store.updateTemplate(t.id, { blocks })
  }
  function addTemplateBlock(t: DayTemplate) {
    const last = t.blocks.at(-1)
    const start = last && last.end < '22:00' ? last.end : '09:00'
    const h = Math.min(23, Number(start.slice(0, 2)) + 1)
    store.updateTemplate(t.id, { blocks: [...t.blocks, { title: 'Chores', start, end: `${String(h).padStart(2, '0')}:${start.slice(3)}`, energy: null, items: [] }] })
  }
  function toggleDay(t: DayTemplate, d: number) {
    store.updateTemplate(t.id, { weekdays: t.weekdays.includes(d) ? t.weekdays.filter((x) => x !== d) : [...t.weekdays, d].sort() })
  }

  const err = (e: unknown) => toast(e instanceof ApiError ? e.message : 'Something went wrong', 'error')

  // Calendar (CalDAV). The password is write-only: the server never sends it back.
  let cal = $state({ url: '', username: '', password: '' })
  $effect(() => {
    const a = store.calendarAccount
    if (a && !cal.url) cal = { url: a.url, username: a.username, password: '' }
  })
  let calBusy = $state<'' | 'test' | 'save' | 'sync'>('')
  let calTest = $state<{ ok: boolean; calendars: string[]; error: string | null } | null>(null)
  const calendars = $derived([...store.calendars.values()].sort((a, b) => a.name.localeCompare(b.name)))
  const calInput = () => ({ url: cal.url.trim(), username: cal.username.trim(), password: cal.password || undefined })
  async function calRun(kind: 'test' | 'save' | 'sync', fn: () => Promise<void>) {
    calBusy = kind
    try {
      await fn()
    } catch (e) {
      err(e)
    } finally {
      calBusy = ''
    }
  }
  const testCal = () => calRun('test', async () => void (calTest = await store.testCalendar(calInput())))
  const saveCal = (e: Event) => {
    e.preventDefault()
    calRun('save', async () => {
      const a = await store.saveCalendarAccount(calInput())
      cal.password = ''
      calTest = null
      if (a?.status === 'ok') toast('Calendar connected')
      else toast('Saved, but the calendar could not be read (see below)', 'error')
    })
  }
  const syncCal = () => calRun('sync', () => store.syncCalendar())
  async function disconnectCal() {
    if (!confirm('Disconnect the calendar? Its events disappear from Streamline (nothing changes on the server).')) return
    await store.disconnectCalendar().catch(err)
    cal = { url: '', username: '', password: '' }
  }
  const when = (ts: string | null) =>
    ts ? new Date(ts).toLocaleString(me.locale || undefined, { dateStyle: 'medium', timeStyle: 'short' }) : 'never'

  // Password
  let current = $state('')
  let next = $state('')
  async function changePassword(e: Event) {
    e.preventDefault()
    try {
      await api.post('/me/password', { current_password: current, new_password: next })
      current = next = ''
      toast('Password changed. Other devices were signed out.')
    } catch (e) {
      err(e)
    }
  }

  // API tokens
  let tokens = $state<ApiToken[]>([])
  let tokenName = $state('')
  let newToken = $state<string | null>(null)
  const loadTokens = async () => {
    try {
      tokens = await api.get<ApiToken[]>('/tokens')
    } catch (e) {
      err(e)
    }
  }
  async function createToken(e: Event) {
    e.preventDefault()
    if (!tokenName.trim()) return
    try {
      const r = await api.post<{ token: string; info: ApiToken }>('/tokens', { name: tokenName.trim() })
      newToken = r.token
      tokenName = ''
      await loadTokens()
    } catch (e) {
      err(e)
    }
  }
  async function revoke(t: ApiToken) {
    if (!confirm(`Revoke token “${t.name}”? Apps using it will be signed out.`)) return
    try {
      await api.del(`/tokens/${t.id}`)
      await loadTokens()
    } catch (e) {
      err(e)
    }
  }

  // Users (admin)
  let users = $state<Me[]>([])
  let nu = $state({ username: '', password: '', display_name: '', is_admin: false })
  const loadUsers = async () => {
    if (!store.me?.is_admin) return
    try {
      users = await api.get<Me[]>('/users')
    } catch (e) {
      err(e)
    }
  }
  async function addUser(e: Event) {
    e.preventDefault()
    try {
      await api.post('/users', nu)
      toast(`Created ${nu.username}`)
      nu = { username: '', password: '', display_name: '', is_admin: false }
      await loadUsers()
    } catch (e) {
      err(e)
    }
  }
  async function resetPassword(u: Me) {
    const pw = prompt(`New password for ${u.username} (min. 8 characters)`)
    if (!pw) return
    try {
      await api.patch(`/users/${u.id}`, { password: pw })
      toast('Password reset')
    } catch (e) {
      err(e)
    }
  }
  async function removeUser(u: Me) {
    if (!confirm(`Delete user ${u.username}?`)) return
    try {
      await api.del(`/users/${u.id}`)
      await loadUsers()
    } catch (e) {
      err(e)
    }
  }

  $effect(() => {
    loadTokens()
    loadUsers()
  })
  // The morning digest (10.6): what today's would say.
  let digestPreview = $state<DigestPreview | null>(null)
  async function previewDigest() {
    try {
      digestPreview = await api.get<DigestPreview>('/me/digest')
    } catch (e) {
      toast(e instanceof ApiError ? e.message : 'Could not load the preview', 'error')
    }
  }
  // Calendar write-back (7.7).
  async function setWriteBack(patch: { write_calendar_id?: string | null; write_titles?: boolean }) {
    try {
      store.calendarAccount = await api.patch<CalendarAccountView>('/calendar/account', patch)
    } catch (e) {
      toast(e instanceof ApiError ? e.message : 'Could not save', 'error')
    }
  }
</script>

<h1>Settings</h1>

<div class="settings-grid">
<a class="card help-link" href="/help"><Icon name="help" /> <span>Help: what you can do and how</span><Icon name="right" size={16} /></a>
<button class="card help-link" onclick={() => (ui.tour = 0)}><Icon name="target" /> <span>Take the tour: a quick walk through the app</span><Icon name="right" size={16} /></button>

<section class="card">
  <h2>Profile</h2>
  <label>
    <span>Display name</span>
    <input type="text" value={me.display_name} onchange={(e) => store.updateMe({ display_name: (e.currentTarget as HTMLInputElement).value })} />
  </label>
  <div class="grid2">
    <label>
      <span>Timezone</span>
      <select value={me.timezone} onchange={(e) => store.updateMe({ timezone: (e.currentTarget as HTMLSelectElement).value })}>
        {#if !zones.includes(me.timezone)}<option value={me.timezone}>{me.timezone}</option>{/if}
        {#each zones as z (z)}<option value={z}>{z}</option>{/each}
      </select>
    </label>
    <label>
      <span>Day ends at</span>
      <input type="time" value={me.day_end} onchange={(e) => store.updateMe({ day_end: (e.currentTarget as HTMLInputElement).value })} />
    </label>
  </div>
  <div class="grid2">
    <label>
      <span>Language for dates</span>
      <select value={me.locale} onchange={(e) => store.updateMe({ locale: (e.currentTarget as HTMLSelectElement).value })}>
        {#if !locales.includes(me.locale)}<option value={me.locale}>{me.locale}</option>{/if}
        {#each locales as l (l)}<option value={l}>{localeName(l)}</option>{/each}
      </select>
    </label>
    <label>
      <span>Week starts on</span>
      <select value={me.week_start} onchange={(e) => store.updateMe({ week_start: Number((e.currentTarget as HTMLSelectElement).value) })}>
        <option value={1}>Monday</option>
        <option value={7}>Sunday</option>
        <option value={6}>Saturday</option>
      </select>
    </label>
  </div>
  <p class="help muted">Example: {sample}. The week start is used by weekly routines and views.</p>
  <p class="help muted">
    Unfinished tasks are carried over or marked missed when your day ends. A time after midnight (e.g. 04:00) keeps
    late evenings on the same day.
  </p>
</section>

<section class="card">
  <h2>Daily planning</h2>
  <label>
    <span>When do you plan?</span>
    <select value={me.plan_mode} onchange={(e) => store.updateMe({ plan_mode: (e.currentTarget as HTMLSelectElement).value as 'evening' | 'morning' | 'both' })}>
      <option value="evening">In the evening: plan tomorrow</option>
      <option value="morning">In the morning: plan today</option>
      <option value="both">Both: plan in the evening, check in the morning</option>
    </select>
  </label>
  <div class="grid2">
    {#if me.plan_mode !== 'morning'}
      <label>
        <span>Evening reminder</span>
        <input type="time" value={me.plan_time_evening} onchange={(e) => store.updateMe({ plan_time_evening: (e.currentTarget as HTMLInputElement).value })} />
      </label>
    {/if}
    {#if me.plan_mode !== 'evening'}
      <label>
        <span>Morning reminder</span>
        <input type="time" value={me.plan_time_morning} onchange={(e) => store.updateMe({ plan_time_morning: (e.currentTarget as HTMLInputElement).value })} />
      </label>
    {/if}
  </div>
  <div class="grid2">
    <label>
      <span>My day starts</span>
      <input type="time" value={me.day_window_start} onchange={(e) => store.updateMe({ day_window_start: (e.currentTarget as HTMLInputElement).value })} />
    </label>
    <label>
      <span>My day ends</span>
      <input type="time" value={me.day_window_end} onchange={(e) => store.updateMe({ day_window_end: (e.currentTarget as HTMLInputElement).value })} />
    </label>
  </div>
  <p class="help muted">
    You get one reminder at the planning time (in the app; phone notifications come later), and Today shows a
    banner until the day is planned. “My day” is the time counted as free when planning.
  </p>
  <label class="check plain">
    <input type="checkbox" checked={store.pref(REALISTIC_PREF, false)} onchange={(e) => store.setPref(REALISTIC_PREF, (e.currentTarget as HTMLInputElement).checked)} />
    Plan with realistic times: count each estimate as long as such tasks usually take you
  </label>
  <p class="help muted">
    Learned from the focus time on finished tasks{store.estimateModel.overall ? ` (${store.estimateModel.overall.n} so far; they take ${store.estimateModel.overall.factor.toFixed(1)}× the estimate)` : '; it needs a few finished tasks with an estimate and focus time first'}. See Trends.
  </p>
</section>

<section class="card" id="notifications">
  <h2>Notifications</h2>
  <p class="help muted">
    Reminders and alerts show inside Streamline while it's open. Turn on notifications to get them on this device even
    when Streamline is closed: on a phone they appear on the lock screen like any app's.
  </p>
  <div class="line">
    <div>
      <strong>This device</strong>
      <div class="muted small">{blocker ?? (pushOn ? 'Notifications are on.' : 'Notifications are off.')}</div>
    </div>
    <div class="row">
      {#if !blocker}<button class="btn small" class:primary={!pushOn} disabled={pushBusy} onclick={togglePush}>{pushBusy ? (pushOn ? 'Turning off…' : 'Turning on…') : pushOn ? 'Turn off' : 'Turn on'}</button>{/if}
      <button class="btn small" onclick={testPush}>Send a test</button>
    </div>
  </div>
  <p class="help muted kinds-title">What to notify about (all devices):</p>
  {#each KINDS as [kind, label] (kind)}
    <label class="check plain"><input type="checkbox" checked={!me.notify_off.includes(kind)} onchange={(e) => toggleKind(kind, (e.currentTarget as HTMLInputElement).checked)} /> {label}</label>
  {/each}
  <div class="digest">
    <label>
      <span>Morning digest: one message with the day ahead (empty = off)</span>
      <input type="time" value={me.digest_time ?? ''} aria-label="Morning digest time" onchange={(e) => store.updateMe({ digest_time: (e.currentTarget as HTMLInputElement).value || null })} />
    </label>
    <button class="btn small" onclick={previewDigest}>Preview</button>
  </div>
  {#if digestPreview}
    <div class="digest-preview card"><strong>{digestPreview.title}</strong><pre>{digestPreview.body}</pre></div>
  {/if}
  <label class="ntfy">
    <span>Also send to ntfy (optional, works without HTTPS): your topic's address</span>
    <input type="url" value={me.ntfy_url ?? ''} placeholder="https://ntfy.sh/your-secret-topic" onchange={(e) => store.updateMe({ ntfy_url: (e.currentTarget as HTMLInputElement).value })} />
  </label>
</section>

<section class="card" id="tracking">
  <h2>Tracking</h2>
  <p class="help muted">
    What you log on the <a href="/tracking">Tracking</a> page and the Today view, in this order. Mood, weight and water
    are built in (hide the ones you don't use); add your own (sleep hours, steps, “took vitamins”…). Quick amounts are
    buttons that each log that much (water: +200 ml), so the day adds up. A reminder time sends a notice if nothing is
    logged by then. Only you can see your tracking and journal.
  </p>
  <label class="inline">
    <span>Units</span>
    <select value={me.unit_system} onchange={(e) => store.updateMe({ unit_system: (e.currentTarget as HTMLSelectElement).value as 'metric' | 'imperial' })}>
      <option value="metric">Metric (kg)</option>
      <option value="imperial">Imperial (lb)</option>
    </select>
  </label>
  {#each store.metricList(true) as m, i (m.id)}
    <div class="line metric-row" class:archived={m.archived}>
      <div class="mname">
        <span class="order">
          <button class="icon-btn" aria-label="Move {m.name} up" disabled={i === 0} onclick={() => store.moveMetric(m.id, -1)}><Icon name="up" size={14} /></button>
          <button class="icon-btn" aria-label="Move {m.name} down" disabled={i === store.metricList(true).length - 1} onclick={() => store.moveMetric(m.id, 1)}><Icon name="down" size={14} /></button>
        </span>
        <input class="emoji-input" type="text" value={m.emoji} maxlength={8} placeholder="🙂" aria-label="Emoji for {m.name}" onchange={(e) => store.updateMetric(m.id, { emoji: (e.currentTarget as HTMLInputElement).value.trim() })} />
        <input class="place-name" type="text" value={m.name} aria-label="Name" onchange={(e) => store.updateMetric(m.id, { name: (e.currentTarget as HTMLInputElement).value })} />
        <span class="muted small">{m.kind === 'yes_no' ? 'yes/no' : m.kind}{m.key === 'weight' ? (me.unit_system === 'imperial' ? ' · lb' : ' · kg') : m.unit ? ` · ${m.unit}` : ''}</span>
      </div>
      <div class="row">
        {#if m.kind === 'number' && m.key !== 'weight'}
          <input
            class="presets-input"
            type="text"
            value={m.presets.join(', ')}
            placeholder="quick amounts"
            aria-label="Quick amounts for {m.name}, separated by commas (at most {MAX_PRESETS})"
            title="Quick amounts, separated by commas (at most {MAX_PRESETS}); each is a button that logs that much"
            onchange={(e) => setPresets(m, (e.currentTarget as HTMLInputElement).value)} />
        {/if}
        <select class="small-select" value={m.aggregate} aria-label="Several a day" title="When logged several times a day" onchange={(e) => store.updateMetric(m.id, { aggregate: (e.currentTarget as HTMLSelectElement).value as 'latest' })}>
          <option value="latest">latest</option>
          <option value="average">average</option>
          <option value="sum">sum</option>
          <option value="max">highest</option>
        </select>
        <input class="small-time" type="time" value={m.reminder_time ?? ''} aria-label="Reminder" title="Remind me if not logged by" onchange={(e) => store.updateMetric(m.id, { reminder_time: (e.currentTarget as HTMLInputElement).value || null })} />
        <a class="btn small" href="/api/v1/metrics/{m.id}/csv" download="{m.name}.csv">CSV</a>
        <label class="btn small file">Import<input type="file" accept=".csv,text/csv,text/plain" onchange={(e) => importCsv(m.id, (e.currentTarget as HTMLInputElement).files?.[0])} /></label>
        <button class="btn small" onclick={() => store.updateMetric(m.id, { archived: !m.archived })}>{m.archived ? 'Show' : 'Hide'}</button>
        {#if !m.key}<button class="btn small danger" onclick={() => confirm(`Delete “${m.name}” and everything logged for it?`) && store.deleteMetric(m.id)}>Delete</button>{/if}
      </div>
    </div>
  {/each}
  <form class="row" onsubmit={addMetric}>
    <input class="emoji-input" type="text" bind:value={nm.emoji} maxlength={8} placeholder="😴" aria-label="Emoji" />
    <input type="text" bind:value={nm.name} placeholder="New metric, e.g. Sleep" aria-label="New metric name" />
    <select bind:value={nm.kind} aria-label="Kind">
      <option value="number">Number</option>
      <option value="scale">Scale 1–5</option>
      <option value="yes_no">Yes / no</option>
    </select>
    {#if nm.kind === 'number'}
      <input class="unit" type="text" bind:value={nm.unit} placeholder="unit, e.g. h" aria-label="Unit" />
      <input class="presets-input" type="text" bind:value={nm.presets} placeholder="quick amounts, e.g. 1, 2" aria-label="Quick amounts, separated by commas" />
    {/if}
    <button class="btn" type="submit">Add</button>
  </form>
  {#if suggestions.length}
    <div class="suggest" role="group" aria-label="Suggestions">
      <span class="muted small">Suggestions:</span>
      {#each suggestions as s (s.name)}
        <button class="chip" onclick={() => store.createMetric({ ...s })}>{s.emoji} {s.name}{s.unit ? ` (${s.unit})` : s.kind === 'scale' ? ` ${s.scale_min}–${s.scale_max}` : ''}</button>
      {/each}
    </div>
  {/if}
  <p class="help muted export">
    Import takes CSV rows of <code>date,value</code> (weight in kg). <a href="/api/v1/export" download="streamline-export.json">Download all your data (JSON)</a>
  </p>
</section>

<section class="card" id="templates">
  <h2>Day templates</h2>
  <p class="help muted">
    Split days into time blocks with a theme (deep work, admin, chores…). A template is used automatically on its
    weekdays; any day can also use another template, or have its blocks changed, from the timeline's <em>Blocks…</em>
    menu. <em>Suggest times</em> in the planner puts hard tasks in “hard” blocks and easy ones in “easy” blocks.
  </p>
  <p class="help">
    <a class="btn small" href="/week-template"><Icon name="columns" size={14} /> Open the week editor</a>
    <span class="muted">Draw blocks on a week grid, put routines and tasks in them, and make week templates for every other
      week or for dates.</span>
  </p>
  {#each store.templateList() as t (t.id)}
    <div class="group card">
      <div class="line top">
        <input class="place-name" type="text" value={t.name} aria-label="Template name" onchange={(e) => store.updateTemplate(t.id, { name: (e.currentTarget as HTMLInputElement).value })} />
        <button class="btn small danger" onclick={() => confirm(`Delete “${t.name}”? Days that used it keep their blocks.`) && store.deleteTemplate(t.id)}>Delete</button>
      </div>
      <div class="days" role="group" aria-label="Weekdays for {t.name}">
        {#each WEEKDAYS as d, i (d)}
          <button class="chip" class:on={t.weekdays.includes(i + 1)} aria-pressed={t.weekdays.includes(i + 1)} onclick={() => toggleDay(t, i + 1)}>{d}</button>
        {/each}
      </div>
      {#each t.blocks as b, i (i)}
        <div class="tblock">
          <input type="text" value={b.title} aria-label="Block theme" onchange={(e) => setBlocks(t, i, { title: (e.currentTarget as HTMLInputElement).value })} />
          <input type="time" value={b.start} aria-label="From" onchange={(e) => setBlocks(t, i, { start: (e.currentTarget as HTMLInputElement).value })} />
          <input type="time" value={b.end} aria-label="To" onchange={(e) => setBlocks(t, i, { end: (e.currentTarget as HTMLInputElement).value })} />
          <select value={b.energy ?? ''} aria-label="Kind of work" onchange={(e) => setBlocks(t, i, { energy: (e.currentTarget as HTMLSelectElement).value || null })}>
            <option value="">Any work</option>
            <option value="hard">Hard tasks</option>
            <option value="medium">Medium tasks</option>
            <option value="easy">Easy tasks</option>
          </select>
          <button class="icon-btn" aria-label="Remove block" onclick={() => setBlocks(t, i, null)}><Icon name="x" size={14} /></button>
        </div>
      {/each}
      <button class="btn small" onclick={() => addTemplateBlock(t)}><Icon name="plus" size={14} /> Block</button>
    </div>
  {/each}
  <button class="btn" onclick={newTemplate}><Icon name="plus" size={16} /> New template</button>
</section>

<section class="card" id="default-tasks">
  <h2>Default tasks</h2>
  <p class="help muted">
    Ready-made tasks you add often, with their steps: <em>Do laundry</em> → sort, wash, hang, fold. Start typing in any
    “Add a task…” field to pick one, or tap the list button there. Make one from any task with <em>Save as default
    task</em>, or here. Changing a default task doesn't change tasks already made from it.
  </p>
  <DefaultTasks />
</section>

<section class="card">
  <h2>Groups</h2>
  <p class="help muted">
    Share projects, tasks and routines with a group (e.g. your family). Everyone in the group sees them, and anyone can
    complete them. Your day plans, focus time and notes stay your own.
  </p>
  {#each store.myGroups() as g (g.id)}
    {@const mine = g.members.find((m) => m.user_id === me.id)}
    {@const canManage = mine?.role === 'owner' || me.is_admin}
    <div class="group card">
      <div class="line top">
        {#if canManage}
          <input class="place-name" type="text" value={g.name} onchange={(e) => store.renameGroup(g.id, (e.currentTarget as HTMLInputElement).value)} aria-label="Group name" />
        {:else}<strong>{g.name}</strong>{/if}
        <div class="row">
          <button class="btn small" onclick={() => confirm(`Leave “${g.name}”? Its shared things disappear from your lists.`) && store.removeMember(g.id, me.id)}>Leave</button>
          {#if canManage}<button class="btn small danger" onclick={() => confirm(`Delete “${g.name}”?`) && store.deleteGroup(g.id)}>Delete</button>{/if}
        </div>
      </div>
      <ul class="members">
        {#each g.members as m (m.user_id)}
          <li>
            <Icon name="users" size={14} /> {m.display_name} <span class="muted small">@{m.username}{m.role === 'owner' ? ' · owner' : ''}</span>
            {#if canManage && m.user_id !== me.id}
              <button class="link" onclick={() => store.addMember(g.id, m.user_id, m.role === 'owner' ? 'member' : 'owner')}>{m.role === 'owner' ? 'make member' : 'make owner'}</button>
              <button class="link danger" onclick={() => store.removeMember(g.id, m.user_id)}>remove</button>
            {/if}
          </li>
        {/each}
      </ul>
      {#if canManage}
        <select
          value=""
          aria-label="Add someone to {g.name}"
          onfocus={loadPeople}
          onchange={(e) => {
            const v = (e.currentTarget as HTMLSelectElement).value
            if (v) store.addMember(g.id, v)
            ;(e.currentTarget as HTMLSelectElement).value = ''
          }}>
          <option value="">+ Add someone…</option>
          {#each people.filter((p) => !g.members.some((m) => m.user_id === p.id)) as p (p.id)}<option value={p.id}>{p.display_name} (@{p.username})</option>{/each}
        </select>
      {/if}
    </div>
  {/each}
  <form class="row" onsubmit={(e) => { e.preventDefault(); if (newGroup.trim()) { store.createGroup(newGroup.trim()); newGroup = '' } }}>
    <input type="text" bind:value={newGroup} placeholder="New group, e.g. Family" />
    <button class="btn" type="submit">Create</button>
  </form>
</section>

<section class="card">
  <h2>Places</h2>
  <p class="help muted">
    Where tasks are done (e.g. Home, Cottage, Town). Pick where you are with the 📍 switcher and lists show only what
    can be done there (plus tasks without a place).
  </p>
  {#if store.placeList().length}
    <div class="where">
      <span>I'm currently at</span>
      <PlaceSwitcher />
    </div>
  {/if}
  {#each store.placeList() as p (p.id)}
    <div class="line">
      <div>
        <input class="place-name" type="text" value={p.name} onchange={(e) => store.updatePlace(p.id, { name: (e.currentTarget as HTMLInputElement).value })} aria-label="Place name" />
        <div class="muted small">
          {#if p.lat !== null}Location saved · within
            <select class="radius" value={p.radius_m} onchange={(e) => store.updatePlace(p.id, { radius_m: Number((e.currentTarget as HTMLSelectElement).value) })}>
              {#each [100, 200, 500, 1000, 3000] as r (r)}<option value={r}>{r < 1000 ? `${r} m` : `${r / 1000} km`}</option>{/each}
            </select>
          {:else}No location (GPS can't detect it){/if}
        </div>
      </div>
      <div class="row">
        {#if canLocate}<button class="btn small" onclick={() => locate(p.id)}>Use my location</button>{/if}
        <button class="btn small danger" onclick={() => confirm(`Delete “${p.name}”? Its tasks become “anywhere”.`) && store.deletePlace(p.id)}>Delete</button>
      </div>
    </div>
  {/each}
  <form class="row" onsubmit={(e) => { e.preventDefault(); if (newPlace.trim()) { store.createPlace(newPlace.trim()); newPlace = '' } }}>
    <input type="text" bind:value={newPlace} placeholder="New place, e.g. Cottage" />
    <button class="btn" type="submit">Add</button>
  </form>
  <label class="check gps">
    <input type="checkbox" checked={store.useGps} disabled={!canLocate} onchange={(e) => store.setUseGps((e.currentTarget as HTMLInputElement).checked)} />
    Detect my place by GPS on this device
  </label>
  <p class="help muted">
    {#if canLocate}Uses places with a saved location; your position stays on this device.{:else}Browsers only allow location access over HTTPS, so this is available when Streamline is opened through HTTPS (see the README).{/if}
  </p>
</section>

<a class="card help-link" href="/summary"><Icon name="book" /><span>Summary &amp; journal</span><Icon name="right" size={16} /></a>
<a class="card help-link" href="/goals"><Icon name="flag" /><span>Goals</span><Icon name="right" size={16} /></a>
<a class="card help-link" href="/rules"><Icon name="checklist" /><span>Rules</span><Icon name="right" size={16} /></a>
<a class="card help-link" href="/trends"><Icon name="chart" /><span>Trends</span><Icon name="right" size={16} /></a>
<a class="card help-link" href="/occasions"><Icon name="gift" /><span>Namedays & birthdays</span><Icon name="right" size={16} /></a>

<section class="card" id="calendar">
  <h2>Calendar</h2>
  <p class="help muted">
    Show your calendar's events in the day view, so plans fit around them. Works with any CalDAV calendar (Nextcloud,
    Fastmail, iCloud with an app-specific password, mailbox.org, Radicale, Baïkal…), the same details you would give
    Evolution or Thunderbird. Read-only: Streamline never changes your calendar. Google Calendar needs OAuth sign-in,
    which isn't supported yet.
  </p>
  <form onsubmit={saveCal}>
    <label><span>CalDAV URL</span><input type="url" bind:value={cal.url} placeholder="https://cloud.example.org/remote.php/dav/" required autocomplete="url" /></label>
    <div class="grid2">
      <label><span>Username</span><input type="text" bind:value={cal.username} autocomplete="username" /></label>
      <label>
        <span>Password{store.calendarAccount?.has_password ? ' (saved; leave empty to keep)' : ''}</span>
        <input type="password" bind:value={cal.password} autocomplete="new-password" placeholder={store.calendarAccount?.has_password ? '••••••••' : ''} />
      </label>
    </div>
    <div class="row">
      <button class="btn" type="button" onclick={testCal} disabled={!!calBusy || !cal.url.trim()}>{calBusy === 'test' ? 'Testing…' : 'Test connection'}</button>
      <button class="btn primary" type="submit" disabled={!!calBusy}>{calBusy === 'save' ? 'Connecting…' : store.calendarAccount ? 'Save' : 'Connect'}</button>
    </div>
  </form>
  {#if calTest}
    <p class="cal-status" class:bad={!calTest.ok} role="status">
      {#if calTest.ok}Connection works. Found {calTest.calendars.length ? calTest.calendars.join(', ') : 'no calendars'}.{:else}{calTest.error}{/if}
    </p>
  {/if}
  {#if store.calendarAccount}
    {@const a = store.calendarAccount}
    <p class="cal-status" class:bad={a.status === 'error'} role="status">
      {#if a.status === 'error'}
        Last sync failed: {a.last_error}. Showing the events from the last good sync.
      {:else if a.status === 'ok'}
        Synced {when(a.last_sync_at)}. Checks for changes every 15 minutes.
      {:else}Not synced yet.{/if}
    </p>
    {#each calendars as c (c.id)}
      <div class="line">
        <label class="check plain">
          <input type="checkbox" checked={c.enabled} onchange={(e) => store.updateCalendar(c.id, { enabled: (e.currentTarget as HTMLInputElement).checked })} />
          {c.name}
        </label>
        <label class="check plain small" title="Count all-day events of this calendar as busy for the whole day">
          <input type="checkbox" checked={c.all_day_busy} onchange={(e) => store.updateCalendarAllDay(c.id, (e.currentTarget as HTMLInputElement).checked)} />
          all-day = busy
        </label>
        <input
          class="swatch"
          type="color"
          value={c.user_color || c.color || '#64748b'}
          aria-label="Colour of {c.name}"
          onchange={(e) => store.updateCalendar(c.id, { user_color: (e.currentTarget as HTMLInputElement).value })} />
      </div>
    {/each}
    <div class="writeback">
      <label>
        <span>Show my tasks with a time in this calendar (as busy)</span>
        <select value={a.write_calendar_id ?? ''} onchange={(e) => setWriteBack({ write_calendar_id: (e.currentTarget as HTMLSelectElement).value || null })}>
          <option value="">Don't write to my calendar</option>
          {#each calendars as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
        </select>
      </label>
      {#if a.write_calendar_id}
        <label class="check plain">
          <input type="checkbox" checked={a.write_titles} onchange={(e) => setWriteBack({ write_titles: (e.currentTarget as HTMLInputElement).checked })} />
          Use task titles (otherwise they show as “Busy”)
        </label>
      {/if}
      <p class="help muted">
        From yesterday to two weeks ahead, kept up to date within a minute; turning it off removes them again. A separate
        calendar (say “Streamline”, made in your calendar app) keeps them apart from your own events.
      </p>
    </div>
    <div class="row">
      <button class="btn small" onclick={syncCal} disabled={!!calBusy}>{calBusy === 'sync' ? 'Syncing…' : 'Sync now'}</button>
      <button class="btn small danger" onclick={disconnectCal}>Disconnect</button>
    </div>
  {/if}
</section>

<ForgeAccounts />

<RemoteProjects />

<section class="card">
  <h2>Focus timer</h2>
  <div class="grid4">
    <label><span>Focus (min)</span><input type="number" min="1" max="180" value={me.focus_work_min} onchange={(e) => store.updateMe({ focus_work_min: Number((e.currentTarget as HTMLInputElement).value) })} /></label>
    <label><span>Short break</span><input type="number" min="1" max="60" value={me.focus_short_break_min} onchange={(e) => store.updateMe({ focus_short_break_min: Number((e.currentTarget as HTMLInputElement).value) })} /></label>
    <label><span>Long break</span><input type="number" min="1" max="120" value={me.focus_long_break_min} onchange={(e) => store.updateMe({ focus_long_break_min: Number((e.currentTarget as HTMLInputElement).value) })} /></label>
    <label><span>Long break every</span><input type="number" min="1" max="12" value={me.focus_long_every} onchange={(e) => store.updateMe({ focus_long_every: Number((e.currentTarget as HTMLInputElement).value) })} /></label>
  </div>
  <label class="check">
    <input type="checkbox" checked={store.pref('focus_sound', true)} onchange={(e) => store.setPref('focus_sound', (e.currentTarget as HTMLInputElement).checked)} />
    Play a sound when an interval ends
  </label>
</section>

<section class="card">
  <h2>Password</h2>
  <form onsubmit={changePassword}>
    <div class="grid2">
      <label><span>Current</span><input type="password" bind:value={current} autocomplete="current-password" required /></label>
      <label><span>New</span><input type="password" bind:value={next} autocomplete="new-password" minlength="8" required /></label>
    </div>
    <button class="btn" type="submit">Change password</button>
  </form>
</section>

<section class="card">
  <h2>API tokens</h2>
  <p class="help muted">For other apps and scripts: send <code>Authorization: Bearer &lt;token&gt;</code> to <code>/api/v1</code>.</p>
  {#if newToken}
    <div class="token-box">
      <p><strong>Copy this token now.</strong> It won't be shown again.</p>
      <code>{newToken}</code>
      <div class="row">
        <button class="btn small" onclick={() => navigator.clipboard?.writeText(newToken!).then(() => toast('Copied'))}>Copy</button>
        <button class="btn small" onclick={() => (newToken = null)}>Done</button>
      </div>
    </div>
  {/if}
  {#each tokens as t (t.id)}
    <div class="line">
      <div>
        <strong>{t.name}</strong>
        <div class="muted small">Created {new Date(t.created_at).toLocaleDateString()} · {t.last_used_at ? `last used ${new Date(t.last_used_at).toLocaleString()}` : 'never used'}</div>
      </div>
      <button class="btn small danger" onclick={() => revoke(t)}>Revoke</button>
    </div>
  {/each}
  <form class="row" onsubmit={createToken}>
    <input type="text" bind:value={tokenName} placeholder="Token name, e.g. “Phone widget”" />
    <button class="btn" type="submit">Create</button>
  </form>
</section>

{#if me.is_admin}
  <section class="card">
    <h2>Users</h2>
    {#each users as u (u.id)}
      <div class="line">
        <div>
          <strong>{u.display_name}</strong>
          <span class="muted small">@{u.username}{u.is_admin ? ' · admin' : ''}</span>
        </div>
        <div class="row">
          <button class="btn small" onclick={() => resetPassword(u)}>Reset password</button>
          {#if u.id !== me.id}<button class="btn small danger" onclick={() => removeUser(u)}>Delete</button>{/if}
        </div>
      </div>
    {/each}
    <form onsubmit={addUser} class="adduser">
      <div class="grid2">
        <label><span>Username</span><input type="text" bind:value={nu.username} required autocomplete="off" /></label>
        <label><span>Display name</span><input type="text" bind:value={nu.display_name} /></label>
        <label><span>Password</span><input type="password" bind:value={nu.password} minlength="8" required autocomplete="new-password" /></label>
        <label class="check"><input type="checkbox" bind:checked={nu.is_admin} /> Admin</label>
      </div>
      <button class="btn" type="submit">Add user</button>
    </form>
  </section>
  <section class="card" id="backups">
    <h2>Backups</h2>
    <p class="help muted">
      The database is copied to <code>data/backups/</code> every day (the newest 7 are kept). Keep a copy of the
      <code>data/</code> folder somewhere else too; restoring is described in the README.
    </p>
    {#each backups as b (b.name)}
      <div class="line">
        <span>{new Date(b.created_at).toLocaleString(me.locale || undefined, { dateStyle: 'medium', timeStyle: 'short' })} <span class="muted small">· {mb(b.bytes)}</span></span>
        <a class="btn small" href="/api/v1/admin/backups/{b.name}" download={b.name}>Download</a>
      </div>
    {:else}<p class="muted small">No backups yet.</p>{/each}
    <button class="btn" onclick={backupNow} disabled={backingUp}>{backingUp ? 'Backing up…' : 'Back up now'}</button>
  </section>
{/if}

{#if android}
  <section class="card" id="android">
    <h2>Android app</h2>
    {#await invoke<DesktopStatus>('status') then s}
      <p class="help muted">
        Connected to <strong>{s.server}</strong> as {s.username}. This phone has its own key, listed under API tokens; signing out removes it. Reminders show
        as phone notifications while the app runs.
      </p>
    {/await}
  </section>
{:else if desktop}
  <section class="card" id="desktop">
    <h2>Desktop app</h2>
    {#await invoke<DesktopStatus>('status') then s}
      {#if s.mode === 'local'}
        <p class="help muted">
          Streamline runs on this computer only; your data stays here (backed up daily into the same folder). To move to a
          server later, start a Streamline server with a copy of this folder as its <code>data</code> folder (see
          <a href="/help#desktop">Help</a>).
        </p>
        <button class="btn small" onclick={() => invoke<string>('open_data_folder').catch((e) => toast(String(e), 'error'))}>Open the data folder</button>
        <form
          class="row local-pw"
          onsubmit={async (e) => {
            e.preventDefault()
            try {
              await invoke('set_local_password', { password: localPw })
              localPw = ''
              toast('Password set: sign in as “me” on a server that uses this data')
            } catch (err) {
              toast(String(err), 'error')
            }
          }}>
          <input type="password" bind:value={localPw} minlength="8" autocomplete="new-password" placeholder="Password for a server later (user “me”)" aria-label="Password for a server later" />
          <button class="btn small" type="submit" disabled={localPw.length < 8}>Set</button>
        </form>
      {:else}
        <p class="help muted">Connected to <strong>{s.server}</strong> as {s.username}. This computer has its own key, listed under API tokens; signing out removes it.</p>
      {/if}
    {/await}
    <label class="check plain">
      <input type="checkbox" checked={autostart} onchange={(e) => setAutostart((e.currentTarget as HTMLInputElement).checked)} />
      Start Streamline when I log in (in the tray, without opening the window)
    </label>
    <p class="help muted">Closing the window keeps Streamline in the tray, so it stays up to date. Quit it from the tray menu.</p>
  </section>
{/if}

<section class="card">
  <button class="btn" onclick={onlogout}><Icon name="logout" size={16} /> {localOnly ? 'Use a server instead' : android ? 'Sign out of this phone' : desktop ? 'Sign out of this computer' : 'Sign out'}</button>
  {#if localOnly}<p class="help muted">Your data stays in its folder on this computer; choosing “This computer only” again brings it back.</p>{/if}
</section>
</div>

<style>
  .writeback {
    margin: 12px 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .writeback label:not(.check) {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .writeback label span {
    font-size: 13px;
    color: var(--muted);
  }
  .digest {
    display: flex;
    align-items: flex-end;
    gap: 8px;
    margin-top: 12px;
    flex-wrap: wrap;
  }
  .digest label {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .digest label span {
    font-size: 13px;
    color: var(--muted);
  }
  .digest-preview {
    margin-top: 8px;
    padding: 10px 12px;
    font-size: 14px;
  }
  .digest-preview pre {
    margin: 4px 0 0;
    font: inherit;
    white-space: pre-wrap;
    color: var(--muted);
  }
  /* Wide screens: two columns of sections instead of very long form fields. */
  @media (min-width: 1280px) {
    .settings-grid {
      columns: auto 460px;
      column-gap: 14px;
    }
    .settings-grid > :global(*) {
      break-inside: avoid;
    }
  }
  h1 {
    font-size: 28px;
    font-weight: 750;
    letter-spacing: -0.02em;
    margin-bottom: 16px;
  }
  .help-link {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 14px 18px;
    margin-bottom: 14px;
    color: var(--accent);
    font-weight: 600;
  }
  .help-link span {
    flex: 1;
  }
  button.help-link {
    width: 100%;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  section {
    padding: 18px;
    margin-bottom: 14px;
  }
  h2 {
    font-size: 16px;
    margin-bottom: 12px;
  }
  label {
    display: block;
    margin-bottom: 12px;
  }
  label span {
    display: block;
    font-size: 12px;
    color: var(--muted);
    margin-bottom: 4px;
  }
  .grid2 {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
    gap: 0 12px;
  }
  .group {
    padding: 10px 12px;
    margin-bottom: 10px;
  }
  .group .top {
    border: 0;
    padding: 0 0 6px;
  }
  .members {
    list-style: none;
    padding: 0;
    margin: 0 0 8px;
  }
  .members li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    padding: 3px 0;
    font-size: 14px;
  }
  .link {
    color: var(--accent);
    font-size: 12px;
  }
  .link.danger {
    color: var(--danger);
  }
  .where {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 8px;
    font-size: 14px;
  }
  .place-name {
    padding: 4px 8px !important;
    font-weight: 600;
    max-width: 220px;
  }
  .radius {
    width: auto !important;
    padding: 0 4px !important;
    font-size: 12px;
  }
  .gps {
    margin-top: 12px;
  }
  .grid4 {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
    gap: 0 12px;
  }
  .help {
    font-size: 13px;
    margin: 0 0 12px;
  }
  code {
    font-size: 12px;
    background: var(--surface-2);
    padding: 1px 5px;
    border-radius: 4px;
    word-break: break-all;
  }
  .token-box {
    background: var(--warn-soft);
    border-radius: var(--radius-sm);
    padding: 12px;
    margin-bottom: 12px;
  }
  .token-box p {
    margin: 0 0 8px;
  }
  .local-pw {
    margin: 10px 0 12px;
  }
  .row {
    display: flex;
    gap: 8px;
    align-items: center;
    margin-top: 8px;
  }
  .line {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    padding: 10px 0;
    border-bottom: 1px solid var(--border);
  }
  .small {
    font-size: 12px;
  }
  .kinds-title {
    margin: 12px 0 4px;
  }
  .ntfy {
    margin-top: 12px;
  }
  #notifications .check.plain {
    padding: 3px 0;
  }
  .inline {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .inline span {
    margin: 0;
  }
  .inline select {
    width: auto;
  }
  .metric-row {
    flex-wrap: wrap;
  }
  .metric-row .row {
    flex-wrap: wrap;
  }
  .metric-row.archived {
    opacity: 0.55;
  }
  .mname {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px 6px;
  }
  .mname .muted {
    flex-basis: 100%;
  }
  .order {
    display: inline-flex;
  }
  .order .icon-btn {
    padding: 2px;
  }
  .order .icon-btn:disabled {
    opacity: 0.3;
  }
  .emoji-input {
    width: 48px !important;
    text-align: center;
  }
  .presets-input {
    max-width: 150px;
    padding: 2px 6px !important;
    font-size: 12px;
  }
  .suggest {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin-top: 8px;
  }
  .small-select,
  .small-time {
    width: auto !important;
    padding: 2px 6px !important;
    font-size: 12px;
  }
  .file {
    position: relative;
    overflow: hidden;
  }
  .file input {
    position: absolute;
    inset: 0;
    opacity: 0;
    cursor: pointer;
  }
  .unit {
    max-width: 120px;
  }
  .export {
    margin-top: 12px;
  }
  .days {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin: 4px 0 10px;
  }
  .chip {
    font-size: 12px;
    padding: 3px 9px;
    border-radius: 999px;
    border: 1px solid var(--border);
    color: var(--muted);
  }
  .chip.on {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-text);
  }
  .tblock {
    display: grid;
    grid-template-columns: minmax(120px, 1fr) 124px 124px minmax(110px, 140px) 28px;
    gap: 6px;
    align-items: center;
    margin-bottom: 6px;
  }
  @media (max-width: 560px) {
    .tblock {
      grid-template-columns: 1fr 1fr;
    }
    .tblock input[type='text'] {
      grid-column: 1 / -1;
    }
  }
  .cal-status {
    font-size: 13px;
    margin: 10px 0 4px;
    color: var(--muted);
  }
  .cal-status.bad {
    color: var(--danger);
  }
  .check.plain {
    padding: 0;
    margin: 0;
  }
  .swatch {
    width: 36px !important;
    height: 28px;
    padding: 0 !important;
    border: 0;
    background: none;
  }
  .adduser {
    margin-top: 16px;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-top: 22px;
  }
</style>
