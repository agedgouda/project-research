<script setup>
import { computed, onMounted, reactive, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { api } from '../api.js'
import CategorySelect from './CategorySelect.vue'
import DeleteSummaryButton from './DeleteSummaryButton.vue'
import {
  communityLabel,
  formatDate,
  scoreClass,
  snippet,
  sourceLabel,
  timeAgo,
} from '../format.js'

const props = defineProps({ topic: { type: Object, required: true } })
const route = useRoute()
const router = useRouter()

const FILTER_KEYS = ['min_relevance', 'source', 'community', 'category', 'since', 'until', 'q', 'page']

const filters = reactive({
  min_relevance: '',
  source: '',
  community: '',
  category: '',
  since: '',
  until: '',
  q: '',
  page: 1,
})

const sources = ref([])
const communities = ref([])
// Only the communities of the chosen source, or all of them.
const communityOptions = computed(() =>
  communities.value.filter((c) => !filters.source || c.source === filters.source),
)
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
    result.value = await api.listSummaries({ ...filters, topic_id: props.topic.id, page_size: 50 })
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
    const query = { tab: 'summaries' }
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
    min_relevance: '',
    source: '',
  community: '',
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
    sources.value = meta.sources
    communities.value = meta.communities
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
      placeholder="Search summaries and tools…"
      @input="applyFilters({ debounce: true })"
    />
    <div class="filter-row">
      <label>
        Min relevance
        <select v-model="filters.min_relevance" @change="applyFilters()">
          <option value="">Any</option>
          <option v-for="n in [3, 5, 6, 7, 8, 9]" :key="n" :value="String(n)">{{ n }}+</option>
        </select>
      </label>
      <label>
        Source
        <select v-model="filters.source" @change="filters.community = ''; applyFilters()">
          <option value="">All</option>
          <option v-for="s in sources" :key="s" :value="s">{{ sourceLabel(s) }}</option>
        </select>
      </label>
      <label>
        Community
        <select v-model="filters.community" @change="applyFilters()">
          <option value="">All</option>
          <option
            v-for="c in communityOptions"
            :key="`${c.source}/${c.community}`"
            :value="c.community"
          >
            {{ communityLabel(c.source, c.community) }}
          </option>
        </select>
      </label>
      <label>
        Category
        <select v-model="filters.category" @change="applyFilters()">
          <option value="">All</option>
          <option v-for="c in topic.categories" :key="c.key" :value="c.key">
            {{ c.name }}{{ c.active ? '' : ' (dropped)' }}
          </option>
          <option value="other">Other</option>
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
      <span>{{ result.total_items }} {{ result.total_items === 1 ? 'summary' : 'summaries' }}</span>
      <span v-if="loading">Loading…</span>
    </div>
    <table class="data">
      <thead>
        <tr>
          <th class="col-date">Date</th>
          <th class="col-sub">Source</th>
          <th>Summary</th>
          <th class="col-tool">Current tool</th>
          <th class="col-cat">Category</th>
          <th class="col-score">Relevance</th>
          <th></th>
        </tr>
      </thead>
      <tbody>
        <tr
          v-for="item in result.items"
          :key="item.id"
          class="summary-row"
          @click="router.push({ name: 'summary', params: { id: item.id } })"
        >
          <td class="col-date" :title="formatDate(item.posted_at)">{{ timeAgo(item.posted_at) }}</td>
          <td class="col-sub">
            {{ sourceLabel(item.source) }}
            <div class="muted small">{{ communityLabel(item.source, item.community) }}</div>
          </td>
          <td>
            <RouterLink :to="{ name: 'summary', params: { id: item.id } }" class="summary-title" @click.stop>
              <span v-if="item.kind === 'comment'" class="pill pill-muted">comment</span>
              {{ snippet(item.summary, 160) }}
            </RouterLink>
          </td>
          <td class="col-tool">{{ item.current_tool || '—' }}</td>
          <td class="col-cat">
            <CategorySelect
              :id="item.id"
              :category="item.category"
              :topic="topic"
              @moved="load"
              @failed="error = $event"
            />
          </td>
          <td class="col-score"><span class="score" :class="scoreClass(item.relevance)">{{ item.relevance }}</span></td>
          <td><DeleteSummaryButton :id="item.id" @deleted="load" @failed="error = $event" /></td>
        </tr>
        <tr v-if="!loading && result.items.length === 0">
          <td colspan="7" class="empty muted">No summaries match these filters.</td>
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
