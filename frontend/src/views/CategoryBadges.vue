<script setup>
import { categoryLabel } from '../format.js'

// A summary's categories as badges. A category in use has the same colour on
// every summary; Other and dropped categories are grey. The name is always
// shown, so nothing depends on the colour alone.
const props = defineProps({
  categories: { type: Array, required: true },
  topic: { type: Object, default: null },
})

// Past twelve categories the colours repeat.
const COLORS = [
  '#257de0', '#f47230', '#00b894', '#f2a600', '#ee7fac', '#008a17',
  '#6a4ce2', '#ec4647', '#00a5c8', '#9c6b3f', '#b03fc4', '#8aa800',
]

function color(key) {
  const used = (props.topic?.categories || []).filter((c) => c.active)
  const i = used.findIndex((c) => c.key === key)
  return i < 0 ? '#8a9099' : COLORS[i % COLORS.length]
}
</script>

<template>
  <span class="badges">
    <span v-for="key in categories" :key="key" class="badge" :style="{ '--badge': color(key) }">
      {{ categoryLabel(topic, key) }}
    </span>
  </span>
</template>

<style scoped>
.badges { display: flex; flex-wrap: wrap; gap: 4px; max-width: 240px; }
.badge {
  padding: 2px 8px; border-radius: 999px; font-size: 12px; line-height: 1.35; white-space: normal;
  color: var(--text); border: 1px solid var(--badge);
  background: color-mix(in srgb, var(--badge) 22%, var(--card));
}
</style>
