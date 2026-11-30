<script setup>
import { computed, ref, watch } from 'vue'
import { api } from '../api.js'
import { communityLabel, sourceLabel } from '../format.js'

const PERIODS = [
  { weeks: 4, label: '4 weeks' },
  { weeks: 12, label: '12 weeks' },
  { weeks: 26, label: '6 months' },
  { weeks: 52, label: '1 year' },
]
const props = defineProps({ topic: { type: Object, required: true } })
const emit = defineEmits(['show-summaries'])

const weeks = ref(12)
// The Monday of the one week shown; empty for the whole period.
const week = ref('')
const weekOptions = ref([])
const data = ref(null)
const loading = ref(false)
const error = ref('')

function addDays(iso, n) {
  const d = new Date(`${iso}T00:00:00Z`)
  d.setUTCDate(d.getUTCDate() + n)
  return d.toISOString().slice(0, 10)
}

let latest = 0
async function load() {
  const mine = ++latest
  loading.value = true
  error.value = ''
  const params = { topic_id: props.topic.id, weeks: weeks.value }
  if (week.value) {
    const today = new Date().toISOString().slice(0, 10)
    const sunday = addDays(week.value, 6)
    params.weeks = 1
    params.until = sunday < today ? sunday : today
  }
  try {
    const result = await api.trends(params)
    if (mine !== latest) return
    data.value = result
    if (!week.value) weekOptions.value = [...result.weeks].reverse()
  } catch (e) {
    if (mine === latest) error.value = e.message
  } finally {
    if (mine === latest) loading.value = false
  }
}

function pickPeriod(n) {
  weeks.value = n
  week.value = ''
}

watch([weeks, week], load, { immediate: true })

function shortDate(iso) {
  return new Date(`${iso}T00:00:00Z`).toLocaleDateString(undefined, {
    month: 'short',
    day: 'numeric',
    timeZone: 'UTC',
  })
}

// ---- bar lists --------------------------------------------------------------

function barList(items) {
  const max = Math.max(1, ...items.map((i) => i.count))
  return items.map((i) => ({ ...i, pct: (i.count / max) * 100 }))
}
const tools = computed(() => barList(data.value?.tools || []))
const communities = computed(() => barList(data.value?.communities || []))

// Every category's total, most first, with Other last.
const categories = computed(() => {
  const d = data.value
  if (!d) return []
  const named = d.categories.filter((c) => c.key !== 'other').sort((a, b) => b.count - a.count)
  const other = d.categories.filter((c) => c.key === 'other')
  return barList([...named, ...other]).map((c) => ({
    ...c,
    label: c.active ? c.name : `${c.name} (dropped)`,
    share: d.total ? Math.round((c.count / d.total) * 100) : 0,
  }))
})

// The category with the most summaries in the period, other than "Other".
const top = computed(() => {
  const d = data.value
  if (!d || !d.total) return null
  const best = d.categories
    .filter((c) => c.key !== 'other' && c.count > 0)
    .sort((a, b) => b.count - a.count)[0]
  if (!best) return null
  return { name: best.name, count: best.count, share: Math.round((best.count / d.total) * 100) }
})

// Change from the previous half of the period to the latest half.
const momentum = computed(() => {
  const rows = data.value?.weeks || []
  if (rows.length < 2) return null
  const half = Math.floor(rows.length / 2)
  const before = rows.slice(0, rows.length - half).reduce((s, r) => s + r.total, 0)
  const after = rows.slice(rows.length - half).reduce((s, r) => s + r.total, 0)
  if (!before) return null
  return Math.round(((after - before) / before) * 100)
})
</script>

<template>
  <div class="viz-root">
    <section class="filters card trends-head">
      <div>
        <p v-if="data" class="muted small">
          Content posted {{ shortDate(data.since) }} – {{ shortDate(data.until) }}. Weeks start on Monday (UTC).
        </p>
      </div>
      <div class="trend-filters">
        <label class="week-filter">
          Week
          <select v-model="week">
            <option value="">All weeks</option>
            <option v-for="w in weekOptions" :key="w.week_start" :value="w.week_start">
              {{ shortDate(w.week_start) }} – {{ shortDate(addDays(w.week_start, 6)) }} ({{ w.total }})
            </option>
          </select>
        </label>
        <div class="segmented" role="radiogroup" aria-label="Period">
          <button
            v-for="p in PERIODS"
            :key="p.weeks"
            class="btn"
            :class="{ 'btn-primary': weeks === p.weeks }"
            role="radio"
            :aria-checked="weeks === p.weeks"
            @click="pickPeriod(p.weeks)"
          >
            {{ p.label }}
          </button>
        </div>
      </div>
    </section>

    <p v-if="error" class="error">{{ error }}</p>

    <section v-if="data" class="stat-row">
      <div class="card stat">
        <div class="stat-label">Summaries</div>
        <div class="stat-value">{{ data.total }}</div>
        <div v-if="momentum !== null" class="muted small">
          {{ momentum >= 0 ? '▲' : '▼' }} {{ Math.abs(momentum) }}% vs. the earlier half of the period
        </div>
      </div>
      <div class="card stat">
        <div class="stat-label">Top category</div>
        <div class="stat-value">{{ top ? `${top.share}%` : '—' }}</div>
        <div class="muted small">{{ top ? `${top.name} · ${top.count} summaries` : 'No categories yet' }}</div>
      </div>
      <div class="card stat">
        <div class="stat-label">Average relevance</div>
        <div class="stat-value">{{ data.avg_relevance ?? '—' }}</div>
        <div class="muted small">out of 10</div>
      </div>
    </section>

    <section v-if="data" class="card">
      <h2>Summaries by category</h2>
      <p class="muted small">A summary can count under several. Click one to see its summaries.</p>
      <ul class="bar-list category-bars">
        <li v-for="c in categories" :key="c.key" :title="`${c.label}: ${c.count} of ${data.total} summaries (${c.share}%)`">
          <a
            class="bar-row"
            href="#"
            @click.prevent="emit('show-summaries', { category: c.key, since: data.since, until: data.until })"
          >
            <span class="bar-name">{{ c.label }}</span>
            <span class="bar-track">
              <span
                v-if="c.count"
                class="bar-fill"
                :class="{ 'bar-other': c.key === 'other' }"
                :style="{ width: `${c.pct}%` }"
              ></span>
            </span>
            <span class="bar-value">{{ c.count }} <span class="muted small">{{ c.share }}%</span></span>
          </a>
        </li>
      </ul>
      <p v-if="data.total === 0" class="muted">No summaries in this period yet.</p>
    </section>

    <div class="trend-lists">
      <section class="card">
        <h2>Tools mentioned</h2>
        <p class="muted small">The tool named in each summary, most mentioned first. Click one to see its summaries.</p>
        <ul v-if="tools.length" class="bar-list">
          <li v-for="t in tools" :key="t.name">
            <a
              class="bar-row"
              href="#"
              @click.prevent="emit('show-summaries', { tool: t.name, since: data.since, until: data.until })"
            >
              <span class="bar-name">{{ t.name }}</span>
              <span class="bar-track"><span class="bar-fill" :style="{ width: `${t.pct}%` }"></span></span>
              <span class="bar-value">{{ t.count }}</span>
            </a>
          </li>
        </ul>
        <p v-else class="muted">No tools named in this period.</p>
      </section>

      <section class="card">
        <h2>Where the content comes from</h2>
        <p class="muted small">Summaries per community. Click one to see its summaries.</p>
        <ul v-if="communities.length" class="bar-list">
          <li v-for="c in communities" :key="`${c.source}/${c.community}`">
            <a
              class="bar-row"
              href="#"
              :title="sourceLabel(c.source)"
              @click.prevent="
                emit('show-summaries', {
                  source: c.source,
                  community: c.community,
                  since: data.since,
                  until: data.until,
                })
              "
            >
              <span class="bar-name">{{ communityLabel(c.source, c.community) }}</span>
              <span class="bar-track"><span class="bar-fill" :style="{ width: `${c.pct}%` }"></span></span>
              <span class="bar-value">{{ c.count }}</span>
            </a>
          </li>
        </ul>
        <p v-else class="muted">No summaries in this period.</p>
      </section>
    </div>

    <p v-if="loading" class="muted small">Loading…</p>
  </div>
</template>

<style scoped>
.viz-root {
  --series-other: #9aa0a8;
  --series-single: #257de0;
}
@media (prefers-color-scheme: dark) {
  .viz-root {
    --series-other: #6b7280;
    --series-single: #338ced;
  }
}

.trends-head { display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap; }
.trends-head p { margin: 0; }
.trend-filters { display: flex; align-items: center; gap: 16px; flex-wrap: wrap; }
.week-filter { display: flex; align-items: center; gap: 6px; }
.segmented { display: flex; gap: 4px; }

.stat-row { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 16px; }
@media (max-width: 760px) { .stat-row { grid-template-columns: 1fr; } }
.stat-label { color: var(--muted); font-size: 12px; }
.stat-value { font-size: 28px; font-weight: 700; line-height: 1.2; margin: 2px 0; }

.trend-lists { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 16px; }
@media (max-width: 760px) { .trend-lists { grid-template-columns: 1fr; } }
.trend-lists p { margin: 0 0 10px; }
.bar-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 8px; }
.bar-list li { display: grid; grid-template-columns: minmax(90px, 30%) 1fr 32px; align-items: center; gap: 10px; }
.bar-list .bar-row {
  grid-column: 1 / -1; display: grid; grid-template-columns: subgrid; align-items: center;
  color: inherit; text-decoration: none;
}
.bar-row:hover .bar-name { text-decoration: underline; }
.bar-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text); }
.bar-track { height: 10px; }
.bar-fill { display: block; height: 100%; min-width: 4px; background: var(--series-single); border-radius: 0 4px 4px 0; }
.bar-value { text-align: right; font-variant-numeric: tabular-nums; color: var(--text); }
.bar-other { background: var(--series-other); }
.category-bars { gap: 10px; margin-top: 8px; }
.category-bars li { grid-template-columns: minmax(120px, 30%) 1fr 72px; }
.category-bars li:hover .bar-fill { opacity: 0.8; }
.category-bars .bar-name { white-space: normal; }
.category-bars .bar-track { height: 16px; }
</style>
