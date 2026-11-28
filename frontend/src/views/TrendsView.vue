<script setup>
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { api } from '../api.js'
import { communityLabel, sourceLabel } from '../format.js'


const PERIODS = [
  { weeks: 4, label: '4 weeks' },
  { weeks: 12, label: '12 weeks' },
  { weeks: 26, label: '6 months' },
  { weeks: 52, label: '1 year' },
]
// Categorical colours, assigned in the topic's fixed category order (oldest
// first) and never cycled. Past eight, categories fold into "Other".
const SLOTS = 8

const props = defineProps({ topic: { type: Object, required: true } })
const emit = defineEmits(['show-summaries'])

const weeks = ref(12)
const data = ref(null)
const loading = ref(false)
const error = ref('')
const showTable = ref(false)

async function load() {
  loading.value = true
  error.value = ''
  try {
    data.value = await api.trends({ topic_id: props.topic.id, weeks: weeks.value })
  } catch (e) {
    error.value = e.message
  } finally {
    loading.value = false
  }
}

watch(weeks, load)

// ---- chart geometry -------------------------------------------------------

const chartEl = ref(null)
const width = ref(720)
const HEIGHT = 260
const M = { top: 12, right: 8, bottom: 28, left: 36 }
const GAP = 2 // surface gap between stacked segments
const RADIUS = 4 // rounded data end

let observer
onMounted(() => {
  load()
  observer = new ResizeObserver(([entry]) => {
    width.value = Math.max(320, Math.floor(entry.contentRect.width))
  })
  if (chartEl.value) observer.observe(chartEl.value)
})
onBeforeUnmount(() => observer?.disconnect())

function niceMax(n) {
  if (n <= 4) return 4
  const step = 10 ** Math.floor(Math.log10(n))
  for (const m of [1, 2, 2.5, 5, 10]) {
    if (m * step >= n) return m * step
  }
  return n
}

// Bottom to top in the stack; the legend and table use the same order.
// Colour follows the category's place in the topic's order, so dropping or
// filtering one never repaints the others.
const SERIES = computed(() => {
  const named = (data.value?.categories || []).filter((c) => c.key !== 'other')
  const shown = named.slice(0, SLOTS).map((c, i) => ({
    key: c.key,
    label: c.active ? c.name : `${c.name} (dropped)`,
    color: `var(--series-${i + 1})`,
  }))
  shown.push({ key: 'other', label: 'Other', color: 'var(--series-other)' })
  return shown
})

// Categories past the eighth are counted under "Other".
const weekRows = computed(() => {
  const keep = new Set(SERIES.value.map((s) => s.key))
  return (data.value?.weeks || []).map((w) => {
    const row = { week_start: w.week_start, total: w.total, avg_relevance: w.avg_relevance, other: 0 }
    for (const [key, n] of Object.entries(w.counts)) {
      if (keep.has(key) && key !== 'other') row[key] = n
      else row.other += n
    }
    for (const s of SERIES.value) row[s.key] = row[s.key] || 0
    return row
  })
})

const chart = computed(() => {
  const rows = weekRows.value
  const plotW = width.value - M.left - M.right
  const plotH = HEIGHT - M.top - M.bottom
  const max = niceMax(Math.max(0, ...rows.map((r) => r.total)))
  const y = (v) => M.top + plotH - (v / max) * plotH
  const band = rows.length ? plotW / rows.length : plotW
  const barW = Math.max(4, Math.min(40, band * 0.6))
  const ticks = [0, 0.25, 0.5, 0.75, 1].map((t) => t * max).filter((v) => Number.isInteger(v))
  const labelEvery = Math.ceil(rows.length / Math.max(1, Math.floor(plotW / 64)))

  const bars = rows.map((r, i) => {
    const x = M.left + i * band + (band - barW) / 2
    let base = 0
    const segments = []
    const visible = SERIES.value.filter((s) => r[s.key] > 0)
    for (const s of SERIES.value) {
      const v = r[s.key]
      if (!v) continue
      const top = y(base + v)
      const bottom = y(base) - (base > 0 ? GAP : 0)
      const isTop = s.key === visible[visible.length - 1].key
      segments.push({ key: s.key, color: s.color, path: segmentPath(x, top, barW, bottom - top, isTop) })
      base += v
    }
    return {
      row: r,
      x,
      band: { x: M.left + i * band, w: band },
      cx: x + barW / 2,
      top: y(r.total),
      segments,
      label: i % labelEvery === 0 ? shortDate(r.week_start) : '',
    }
  })
  return { bars, ticks, y, plotW, max }
})

function segmentPath(x, top, w, h, rounded) {
  h = Math.max(0, h)
  const r = rounded ? Math.min(RADIUS, w / 2, h) : 0
  return [
    `M${x},${top + h}`,
    `V${top + r}`,
    r ? `Q${x},${top} ${x + r},${top}` : '',
    `H${x + w - r}`,
    r ? `Q${x + w},${top} ${x + w},${top + r}` : '',
    `V${top + h}`,
    'Z',
  ].join(' ')
}

function shortDate(iso) {
  return new Date(`${iso}T00:00:00Z`).toLocaleDateString(undefined, {
    month: 'short',
    day: 'numeric',
    timeZone: 'UTC',
  })
}

// ---- hover ------------------------------------------------------------------

const hover = ref(null)
const tooltipStyle = computed(() => {
  if (!hover.value) return {}
  const left = Math.min(Math.max(hover.value.cx, 90), width.value - 90)
  return { left: `${left}px`, top: `${Math.max(0, hover.value.top - 8)}px` }
})

// ---- side lists -------------------------------------------------------------

function barList(items) {
  const max = Math.max(1, ...items.map((i) => i.count))
  return items.map((i) => ({ ...i, pct: (i.count / max) * 100 }))
}
const tools = computed(() => barList(data.value?.tools || []))
const communities = computed(() => barList(data.value?.communities || []))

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
  const rows = weekRows.value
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
          Content posted {{ shortDate(data.since) }} – {{ shortDate(data.until) }}, by week (Monday start, UTC).
        </p>
      </div>
      <div class="segmented" role="radiogroup" aria-label="Period">
        <button
          v-for="p in PERIODS"
          :key="p.weeks"
          class="btn"
          :class="{ 'btn-primary': weeks === p.weeks }"
          role="radio"
          :aria-checked="weeks === p.weeks"
          @click="weeks = p.weeks"
        >
          {{ p.label }}
        </button>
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

    <section class="card">
      <div class="chart-head">
        <h2>Summaries per week</h2>
        <div class="chart-tools">
          <ul class="legend">
            <li v-for="s in SERIES" :key="s.key">
              <span class="swatch" :style="{ background: s.color }"></span>{{ s.label }}
            </li>
          </ul>
          <button class="btn btn-ghost small" @click="showTable = !showTable">
            {{ showTable ? 'Show chart' : 'Show table' }}
          </button>
        </div>
      </div>

      <div v-show="!showTable" ref="chartEl" class="chart" @mouseleave="hover = null">
        <svg
          :width="width"
          :height="HEIGHT"
          role="img"
          :aria-label="`Summaries per week, ${data ? data.total : 0} in total`"
        >
          <g class="grid">
            <g v-for="t in chart.ticks" :key="t">
              <line :x1="M.left" :x2="M.left + chart.plotW" :y1="chart.y(t)" :y2="chart.y(t)" />
              <text :x="M.left - 6" :y="chart.y(t)" dy="0.32em" text-anchor="end">{{ t }}</text>
            </g>
          </g>
          <g v-for="b in chart.bars" :key="b.row.week_start">
            <path
              v-for="s in b.segments"
              :key="s.key"
              :d="s.path"
              :fill="s.color"
              :class="{ dim: hover && hover.row.week_start !== b.row.week_start }"
            />
            <text v-if="b.label" class="axis-label" :x="b.cx" :y="HEIGHT - 8" text-anchor="middle">{{ b.label }}</text>
            <rect
              class="hit"
              :x="b.band.x"
              :y="M.top"
              :width="b.band.w"
              :height="HEIGHT - M.top - M.bottom"
              @mouseenter="hover = b"
              @focus="hover = b"
              @blur="hover = null"
              tabindex="0"
              :aria-label="`Week of ${shortDate(b.row.week_start)}: ${b.row.total} summaries`"
            />
          </g>
        </svg>
        <div v-if="hover" class="tooltip" :style="tooltipStyle">
          <div class="tooltip-title">Week of {{ shortDate(hover.row.week_start) }}</div>
          <div v-for="s in SERIES" :key="s.key" class="tooltip-row">
            <span class="swatch" :style="{ background: s.color }"></span>
            <span>{{ s.label }}</span>
            <span class="tooltip-value">{{ hover.row[s.key] }}</span>
          </div>
          <div class="tooltip-row tooltip-total">
            <span></span><span>Total</span><span class="tooltip-value">{{ hover.row.total }}</span>
          </div>
          <div v-if="hover.row.avg_relevance !== null" class="muted small">Average relevance {{ hover.row.avg_relevance }}</div>
        </div>
        <p v-if="data && data.total === 0" class="muted empty-chart">No summaries in this period yet.</p>
      </div>

      <table v-if="showTable" class="data data-table">
        <thead>
          <tr>
            <th>Week of</th>
            <th v-for="s in SERIES" :key="s.key">{{ s.label }}</th>
            <th>Total</th>
            <th>Average relevance</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="r in weekRows" :key="r.week_start">
            <td>{{ shortDate(r.week_start) }}</td>
            <td v-for="s in SERIES" :key="s.key">{{ r[s.key] }}</td>
            <td>{{ r.total }}</td>
            <td>{{ r.avg_relevance ?? '—' }}</td>
          </tr>
        </tbody>
      </table>
    </section>

    <div class="trend-lists">
      <section class="card">
        <h2>Tools people are leaving</h2>
        <p class="muted small">The current tool named in each summary, most mentioned first.</p>
        <ul v-if="tools.length" class="bar-list">
          <li v-for="t in tools" :key="t.name">
            <span class="bar-name">{{ t.name }}</span>
            <span class="bar-track"><span class="bar-fill" :style="{ width: `${t.pct}%` }"></span></span>
            <span class="bar-value">{{ t.count }}</span>
          </li>
        </ul>
        <p v-else class="muted">No tools named in this period.</p>
      </section>

      <section class="card">
        <h2>Where the content comes from</h2>
        <p class="muted small">Summaries per community.</p>
        <ul v-if="communities.length" class="bar-list">
          <li v-for="c in communities" :key="`${c.source}/${c.community}`">
            <a
              class="bar-name"
              href="#"
              :title="sourceLabel(c.source)"
              @click.prevent="emit('show-summaries', { source: c.source, community: c.community })"
            >
              {{ communityLabel(c.source, c.community) }}
            </a>
            <span class="bar-track"><span class="bar-fill" :style="{ width: `${c.pct}%` }"></span></span>
            <span class="bar-value">{{ c.count }}</span>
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
  --series-1: #257de0;
  --series-2: #f47230;
  --series-3: #00b894;
  --series-4: #f2a600;
  --series-5: #ee7fac;
  --series-6: #008a17;
  --series-7: #6a4ce2;
  --series-8: #ec4647;
  --series-other: #9aa0a8;
  --series-single: #257de0;
  --grid: color-mix(in srgb, var(--muted) 22%, transparent);
}
@media (prefers-color-scheme: dark) {
  .viz-root {
    --series-1: #338ced;
    --series-2: #e76624;
    --series-3: #00a888;
    --series-4: #d28e05;
    --series-5: #e24d8b;
    --series-6: #0aac23;
    --series-7: #9887ef;
    --series-8: #eb6263;
    --series-other: #6b7280;
    --series-single: #338ced;
  }
}

.trends-head { display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap; }
.trends-head p { margin: 0; }
.segmented { display: flex; gap: 4px; }

.stat-row { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 16px; }
@media (max-width: 760px) { .stat-row { grid-template-columns: 1fr; } }
.stat-label { color: var(--muted); font-size: 12px; }
.stat-value { font-size: 28px; font-weight: 700; line-height: 1.2; margin: 2px 0; }

.chart-head { display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap; margin-bottom: 8px; }
.chart-head h2 { margin: 0; }
.chart-tools { display: flex; align-items: center; gap: 12px; }
.legend { display: flex; gap: 14px; list-style: none; margin: 0; padding: 0; font-size: 12px; color: var(--text); }
.legend li { display: flex; align-items: center; gap: 6px; }
.swatch { width: 10px; height: 10px; border-radius: 2px; display: inline-block; flex: none; }

.chart { position: relative; width: 100%; }
.chart svg { display: block; }
.grid line { stroke: var(--grid); stroke-width: 1; }
.grid text, .axis-label { fill: var(--muted); font-size: 11px; }
.dim { opacity: 0.45; }
.hit { fill: transparent; cursor: default; outline: none; }
.empty-chart { position: absolute; inset: 0; display: flex; align-items: center; justify-content: center; margin: 0; }

.tooltip {
  position: absolute; transform: translate(-50%, -100%); pointer-events: none;
  background: var(--card); color: var(--text); border: 1px solid var(--border); border-radius: 6px;
  padding: 8px 10px; font-size: 12px; min-width: 170px; box-shadow: 0 4px 14px rgb(0 0 0 / 12%);
}
.tooltip-title { font-weight: 600; margin-bottom: 4px; }
.tooltip-row { display: grid; grid-template-columns: 10px 1fr auto; gap: 6px; align-items: center; }
.tooltip-value { font-variant-numeric: tabular-nums; font-weight: 600; }
.tooltip-total { border-top: 1px solid var(--border); margin-top: 4px; padding-top: 4px; }

.data-table td, .data-table th { font-variant-numeric: tabular-nums; }

.trend-lists { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 16px; }
@media (max-width: 760px) { .trend-lists { grid-template-columns: 1fr; } }
.trend-lists p { margin: 0 0 10px; }
.bar-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 8px; }
.bar-list li { display: grid; grid-template-columns: minmax(90px, 30%) 1fr 32px; align-items: center; gap: 10px; }
.bar-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text); }
.bar-track { height: 10px; }
.bar-fill { display: block; height: 100%; min-width: 4px; background: var(--series-single); border-radius: 0 4px 4px 0; }
.bar-value { text-align: right; font-variant-numeric: tabular-nums; color: var(--text); }
</style>
