<script setup>
import { computed, onMounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { api } from '../api.js'
import SummaryListView from './SummaryListView.vue'
import TrendsView from './TrendsView.vue'
import PromptsView from './PromptsView.vue'
import TopicsView from './TopicsView.vue'

// The main page. Each view is a tab here, not a separate page. Summaries,
// Trends and Prompts show the topic picked above the tabs; Topics manages
// every topic.
const TABS = [
  { key: 'summaries', label: 'Summaries', component: SummaryListView, perTopic: true },
  { key: 'trends', label: 'Trends', component: TrendsView, perTopic: true },
  { key: 'prompts', label: 'Prompts', component: PromptsView, perTopic: true },
  { key: 'topics', label: 'Topics', component: TopicsView, perTopic: false },
]
const STORAGE_KEY = 'research.topicId'

const active = ref('summaries')
const router = useRouter()
const topics = ref([])
const sources = ref([])
const topicId = ref(Number(localStorage.getItem(STORAGE_KEY)) || null)
const error = ref('')

const topic = computed(() => topics.value.find((t) => t.id === topicId.value) || null)
const activeTab = computed(() => TABS.find((t) => t.key === active.value))

async function loadTopics() {
  try {
    const res = await api.topics()
    topics.value = res.topics
    sources.value = res.sources
    if (!topics.value.some((t) => t.id === topicId.value)) {
      topicId.value = topics.value[0]?.id ?? null
    }
  } catch (e) {
    error.value = e.message
  }
}

watch(topicId, (id) => {
  if (id) localStorage.setItem(STORAGE_KEY, String(id))
})

function onTopicSaved(saved) {
  const i = topics.value.findIndex((t) => t.id === saved.id)
  if (i >= 0) topics.value[i] = saved
  else topics.value.push(saved)
  if (!topicId.value) topicId.value = saved.id
}

// From a Trends list: open the Summaries tab filtered to that community.
async function showSummaries(filters) {
  await router.replace({ name: 'home', query: filters })
  active.value = 'summaries'
}

function listeners(key) {
  if (key === 'trends') return { 'show-summaries': showSummaries }
  if (key === 'topics') return { saved: onTopicSaved }
  return {}
}

onMounted(loadTopics)
</script>

<template>
  <div class="topic-bar">
    <label v-if="topics.length" class="topic-picker">
      Topic
      <select v-model="topicId">
        <option v-for="t in topics" :key="t.id" :value="t.id">
          {{ t.name }}{{ t.enabled ? '' : ' (off)' }}
        </option>
      </select>
    </label>
    <span v-else class="muted small">No topics yet. Add one on the Topics tab.</span>
  </div>
  <p v-if="error" class="error">{{ error }}</p>

  <div class="tabs" role="tablist">
    <button
      v-for="t in TABS"
      :key="t.key"
      class="tab"
      :class="{ active: active === t.key }"
      role="tab"
      :aria-selected="active === t.key"
      @click="active = t.key"
    >
      {{ t.label }}
    </button>
  </div>

  <template v-if="activeTab.perTopic">
    <component
      :is="activeTab.component"
      v-if="topic"
      :key="`${activeTab.key}-${topic.id}`"
      :topic="topic"
      v-on="listeners(activeTab.key)"
    />
  </template>
  <component
    :is="activeTab.component"
    v-else
    :topics="topics"
    :sources="sources"
    v-on="listeners(activeTab.key)"
  />
</template>
