<script setup>
import { onMounted, reactive, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { api } from '../api.js'
import { CATEGORY_LABELS, formatDate, scoreClass, snippet, timeAgo } from '../format.js'

const route = useRoute()
const router = useRouter()

const FILTER_KEYS = ['status', 'min_score', 'subreddit', 'category', 'since', 'until', 'q', 'page']

const filters = reactive({
  status: 'new',
  min_score: '',
  subreddit: '',
  category: '',
  since: '',
  until: '',
  q: '',
  page: 1,
})

const subreddits = ref([])
const result = ref({ items: [], page: 1, total_pages: 0, total_items: 0 })
const loading = ref(false)
const error = ref('')

function readQuery() {
  for (const key of FILTER_KEYS) {
    if (route.query[key] !== undefined) filters[key] = route.query[key]
  }
  filters.page = Number(filters.page) || 1
}

async function load() {
  loading.value = true
  error.value = ''
  try {
    result.value = await api.listLeads({ ...filters, page_size: 50 })
  } catch (e) {
    error.value = e.message
  } finally {
    loading.value = false
  }
}

let searchTimer
function applyFilters({ debounce = false, keepPage = false } = {}) {
  if (!keepPage) filters.page = 1
  clearTimeout(searchTimer)
  const push = () => {
    const query = {}
    for (const key of FILTER_KEYS) {
      if (filters[key] !== '' && filters[key] !== null) query[key] = String(filters[key])
    }
    router.replace({ query })
  }
  if (debounce) searchTimer = setTimeout(push, 250)
  else push()
}

function resetFilters() {
  Object.assign(filters, {
    status: '',
    min_score: '',
    subreddit: '',
    category: '',
    since: '',
    until: '',
    q: '',
    page: 1,
  })
  applyFilters()
}

function goToPage(p) {
  filters.page = p
  applyFilters({ keepPage: true })
}

watch(
  () => route.query,
  () => {
    readQuery()
    load()
  },
)

onMounted(async () => {
  readQuery()
  load()
  try {
    const meta = await api.meta()
    subreddits.value = meta.subreddits
  } catch {
    /* filter list is optional */
  }
})
</script>

<template>
  <section class="filters card">
    <input
      v-model="filters.q"
      class="search"
      type="search"
      placeholder="Search summaries, angles, tools, notes…"
      @input="applyFilters({ debounce: true })"
    />
    <div class="filter-row">
      <label>
        Status
        <select v-model="filters.status" @change="applyFilters()">
          <option value="">All</option>
          <option value="new">New</option>
          <option value="replied">Replied</option>
          <option value="ignored">Ignored</option>
        </select>
      </label>
      <label>
        Min score
        <select v-model="filters.min_score" @change="applyFilters()">
          <option value="">Any</option>
          <option v-for="n in [3, 5, 6, 7, 8, 9]" :key="n" :value="String(n)">{{ n }}+</option>
        </select>
      </label>
      <label>
        Subreddit
        <select v-model="filters.subreddit" @change="applyFilters()">
          <option value="">All</option>
          <option v-for="s in subreddits" :key="s" :value="s">r/{{ s }}</option>
        </select>
      </label>
      <label>
        Category
        <select v-model="filters.category" @change="applyFilters()">
          <option value="">All</option>
          <option value="too_complex">Too complex</option>
          <option value="no_tool">No tool yet</option>
        </select>
      </label>
      <label>
        From
        <input v-model="filters.since" type="date" @change="applyFilters()" />
      </label>
      <label>
        To
        <input v-model="filters.until" type="date" @change="applyFilters()" />
      </label>
      <button class="btn btn-ghost" @click="resetFilters">Clear</button>
    </div>
  </section>

  <p v-if="error" class="error">{{ error }}</p>

  <section class="card table-card">
    <div class="table-meta muted small">
      <span>{{ result.total_items }} lead{{ result.total_items === 1 ? '' : 's' }}</span>
      <span v-if="loading">Loading…</span>
    </div>
    <table class="leads">
      <thead>
        <tr>
          <th class="col-date">Date</th>
          <th class="col-sub">Subreddit</th>
          <th>Summary</th>
          <th class="col-tool">Current tool</th>
          <th class="col-cat">Category</th>
          <th class="col-score">Fit</th>
          <th class="col-status">Status</th>
        </tr>
      </thead>
      <tbody>
        <tr
          v-for="lead in result.items"
          :key="lead.id"
          class="lead-row"
          @click="router.push({ name: 'lead', params: { id: lead.id } })"
        >
          <td class="col-date" :title="formatDate(lead.created_at)">{{ timeAgo(lead.created_at) }}</td>
          <td class="col-sub">r/{{ lead.subreddit }}</td>
          <td>
            <RouterLink :to="{ name: 'lead', params: { id: lead.id } }" class="lead-title" @click.stop>
              <span v-if="lead.kind === 'comment'" class="pill pill-muted">comment</span>
              {{ snippet(lead.summary, 160) }}
            </RouterLink>
          </td>
          <td class="col-tool">{{ lead.current_tool || '—' }}</td>
          <td class="col-cat">
            <span class="pill" :class="`cat-${lead.category}`">{{ CATEGORY_LABELS[lead.category] || lead.category }}</span>
          </td>
          <td class="col-score"><span class="score" :class="scoreClass(lead.fit_score)">{{ lead.fit_score }}</span></td>
          <td class="col-status"><span class="pill" :class="`status-${lead.status}`">{{ lead.status }}</span></td>
        </tr>
        <tr v-if="!loading && result.items.length === 0">
          <td colspan="7" class="empty muted">No leads match these filters.</td>
        </tr>
      </tbody>
    </table>
    <div v-if="result.total_pages > 1" class="pager">
      <button class="btn btn-ghost" :disabled="filters.page <= 1" @click="goToPage(filters.page - 1)">← Prev</button>
      <span class="muted small">Page {{ filters.page }} of {{ result.total_pages }}</span>
      <button class="btn btn-ghost" :disabled="filters.page >= result.total_pages" @click="goToPage(filters.page + 1)">Next →</button>
    </div>
  </section>
</template>
