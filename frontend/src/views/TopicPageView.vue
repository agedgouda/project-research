<script setup>
import { computed, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { api } from '../api.js'
import SummaryListView from './SummaryListView.vue'
import TrendsView from './TrendsView.vue'
import PromptsView from './PromptsView.vue'
import TopicSettings from './TopicSettings.vue'

// One topic's page: everything about it, as tabs. /topics/new is the form
// for a new topic; saving it opens the new topic's own page.
const props = defineProps({ id: { type: String, required: true } })
const route = useRoute()
const router = useRouter()

const TABS = [
  { key: 'trends', label: 'Trends' },
  { key: 'summaries', label: 'Summaries' },
  { key: 'prompts', label: 'Prompts' },
  { key: 'settings', label: 'Settings' },
]

const topic = ref(null)
const sources = ref([])
const active = ref('trends')
const error = ref('')
const isNew = computed(() => props.id === 'new')

async function load() {
  error.value = ''
  topic.value = null
  try {
    if (isNew.value) {
      sources.value = (await api.topics()).sources
    } else {
      const [one, list] = await Promise.all([api.getTopic(props.id), api.topics()])
      topic.value = one
      sources.value = list.sources
    }
  } catch (e) {
    error.value = e.message
  }
}

// Trends first, unless the address names a tab.
watch(() => props.id, () => {
  active.value = TABS.some((t) => t.key === route.query.tab) ? route.query.tab : 'trends'
  load()
}, { immediate: true })

// The tab is kept in the address, so going back returns to it.
function selectTab(key) {
  active.value = key
  router.replace({ query: { ...route.query, tab: key } })
}

function onSaved(saved) {
  if (isNew.value) {
    router.push({ name: 'topic', params: { id: saved.id } })
  } else {
    topic.value = saved
  }
}

// From a Trends list: open the Summaries tab filtered to that community.
async function showSummaries(filters) {
  await router.replace({ query: { ...filters, tab: 'summaries' } })
  active.value = 'summaries'
}
</script>

<template>
  <RouterLink :to="{ name: 'topics' }" class="back muted small">← All topics</RouterLink>
  <p v-if="error" class="error">{{ error }}</p>

  <template v-if="isNew">
    <h1 class="page-title">New topic</h1>
    <TopicSettings v-if="sources.length" :topic="null" :sources="sources" @saved="onSaved" />
  </template>

  <template v-else-if="topic">
    <div class="page-head">
      <h1 class="page-title">{{ topic.name }}</h1>
      <span class="pill" :class="{ 'pill-off': !topic.enabled }">{{ topic.enabled ? 'On' : 'Off' }}</span>
    </div>

    <div class="tabs" role="tablist">
      <button
        v-for="t in TABS"
        :key="t.key"
        class="tab"
        :class="{ active: active === t.key }"
        role="tab"
        :aria-selected="active === t.key"
        @click="selectTab(t.key)"
      >
        {{ t.label }}
      </button>
    </div>

    <SummaryListView v-if="active === 'summaries'" :key="`s-${topic.id}`" :topic="topic" />
    <TrendsView
      v-else-if="active === 'trends'"
      :key="`t-${topic.id}`"
      :topic="topic"
      @show-summaries="showSummaries"
    />
    <PromptsView v-else-if="active === 'prompts'" :key="`p-${topic.id}`" :topic="topic" />
    <TopicSettings v-else :topic="topic" :sources="sources" @saved="onSaved" />
  </template>
</template>
