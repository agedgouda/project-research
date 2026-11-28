<script setup>
import { onMounted, ref } from 'vue'
import { api } from '../api.js'
import { SOURCE_NAMES } from '../format.js'

// The main page: every topic, linking to its own page.
const topics = ref([])
const loaded = ref(false)
const error = ref('')

onMounted(async () => {
  try {
    topics.value = (await api.topics()).topics
  } catch (e) {
    error.value = e.message
  } finally {
    loaded.value = true
  }
})
</script>

<template>
  <div class="page-head">
    <h1 class="page-title">Topics</h1>
    <RouterLink :to="{ name: 'topic', params: { id: 'new' } }" class="btn btn-primary">New topic</RouterLink>
  </div>
  <p v-if="error" class="error">{{ error }}</p>
  <p v-if="loaded && !topics.length && !error" class="muted">
    No topics yet. Create one to start collecting summaries.
  </p>

  <div class="topic-cards">
    <RouterLink
      v-for="t in topics"
      :key="t.id"
      :to="{ name: 'topic', params: { id: t.id } }"
      class="card topic-card"
    >
      <div class="topic-card-head">
        <strong>{{ t.name }}</strong>
        <span class="pill" :class="{ 'pill-off': !t.enabled }">{{ t.enabled ? 'On' : 'Off' }}</span>
      </div>
      <div class="topic-stats">
        <div>
          <div class="stat-value-sm">{{ t.summaries_this_week }}</div>
          <div class="muted small">this week</div>
        </div>
        <div>
          <div class="stat-value-sm">{{ t.summary_count }}</div>
          <div class="muted small">summaries in all</div>
        </div>
        <div>
          <div class="stat-value-sm">{{ t.categories.filter((c) => c.active).length }}</div>
          <div class="muted small">categories</div>
        </div>
      </div>
      <div class="muted small">{{ t.sources.map((s) => SOURCE_NAMES[s] || s).join(' · ') || 'No sources' }}</div>
    </RouterLink>
  </div>
</template>
