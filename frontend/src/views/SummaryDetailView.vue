<script setup>
import { onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { api } from '../api.js'
import CategorySelect from './CategorySelect.vue'
import DeleteSummaryButton from './DeleteSummaryButton.vue'
import {
  categoryLabel,
  SEGMENT_LABELS,
  TEAM_SIZE_LABELS,
  communityLabel,
  formatDateTime,
  scoreClass,
  sourceLabel,
  timeAgo,
} from '../format.js'

const props = defineProps({ id: { type: String, required: true } })

const router = useRouter()

// A summary of content; it can be moved to another category or deleted, but not edited. Nothing here identifies a person.
const item = ref(null)
const topic = ref(null)
const error = ref('')

onMounted(async () => {
  try {
    item.value = await api.getSummary(props.id)
    const { topics } = await api.topics()
    topic.value = topics.find((t) => t.id === item.value.topic_id) || null
  } catch (e) {
    error.value = e.message
  }
})
</script>

<template>
  <RouterLink
    v-if="item"
    :to="{ name: 'topic', params: { id: String(item.topic_id) }, query: { tab: 'summaries' } }"
    class="back muted small"
  >
    ← {{ topic ? topic.name : 'Back to the topic' }}
  </RouterLink>
  <RouterLink v-else :to="{ name: 'topics' }" class="back muted small">← All topics</RouterLink>
  <p v-if="error" class="error">{{ error }}</p>

  <div v-if="item" class="detail">
    <section class="card">
      <div class="post-meta muted small">
        <span>{{ sourceLabel(item.source) }} · {{ communityLabel(item.source, item.community) }}</span>
        <span>·</span>
        <span>{{ item.kind }}</span>
        <span>·</span>
        <span :title="formatDateTime(item.posted_at)">posted {{ timeAgo(item.posted_at) }}</span>
      </div>
      <h2>Summary</h2>
      <p class="summary-text">{{ item.summary }}</p>
      <h2>Pain points</h2>
      <ul class="pain-points">
        <li v-for="(p, i) in item.pain_points" :key="i">{{ p }}</li>
        <li v-if="!item.pain_points.length" class="muted">None listed</li>
      </ul>
    </section>

    <aside class="card">
      <div class="side-head">
        <span class="muted small">Relevance</span>
        <span class="score score-lg" :class="scoreClass(item.relevance)">{{ item.relevance }}/10</span>
      </div>
      <dl class="facts">
        <dt>Topic</dt>
        <dd>{{ topic ? topic.name : '—' }}</dd>
        <dt>Categories</dt>
        <dd>
          <CategorySelect
            v-if="topic"
            :id="item.id"
            :categories="item.categories"
            :topic="topic"
            @moved="item.categories = $event"
            @failed="error = $event"
          />
          <template v-else>{{ item.categories.map((key) => categoryLabel(topic, key)).join(', ') }}</template>
        </dd>
        <dt>Theme</dt>
        <dd>{{ item.theme || '—' }}</dd>
        <dt>Tool</dt>
        <dd>{{ item.current_tool || '—' }}</dd>
        <dt>Segment</dt>
        <dd>{{ SEGMENT_LABELS[item.segment] || item.segment }}</dd>
        <dt>Team size</dt>
        <dd>{{ TEAM_SIZE_LABELS[item.team_size] || item.team_size }}</dd>
        <dt>Saved</dt>
        <dd>{{ formatDateTime(item.created_at) }}</dd>
      </dl>
      <p>
        <DeleteSummaryButton
          :id="item.id"
          @deleted="router.push({ name: 'topic', params: { id: String(item.topic_id) }, query: { tab: 'summaries' } })"
          @failed="error = $event"
        />
      </p>
    </aside>
  </div>
</template>
