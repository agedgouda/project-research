<script setup>
import { ref } from 'vue'
import { useRouter } from 'vue-router'
import SummaryListView from './SummaryListView.vue'
import TrendsView from './TrendsView.vue'
import PromptsView from './PromptsView.vue'

// The main page. Each view is a tab here, not a separate page.
const TABS = [
  { key: 'summaries', label: 'Summaries', component: SummaryListView },
  { key: 'trends', label: 'Trends', component: TrendsView },
  { key: 'prompts', label: 'Prompts', component: PromptsView },
]
const active = ref('summaries')
const router = useRouter()

// From a Trends list: open the Summaries tab filtered to that community.
async function showSummaries(filters) {
  await router.replace({ name: 'home', query: filters })
  active.value = 'summaries'
}
</script>

<template>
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
  <template v-for="t in TABS" :key="t.key">
    <component
      :is="t.component"
      v-if="active === t.key"
      v-on="t.key === 'trends' ? { 'show-summaries': showSummaries } : {}"
    />
  </template>
</template>
