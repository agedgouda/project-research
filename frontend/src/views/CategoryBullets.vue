<script setup>
import { categoryLabel } from '../format.js'

// A summary's categories as a bulleted list.
defineProps({
  categories: { type: Array, required: true },
  topic: { type: Object, default: null },
})
</script>

<template>
  <ul class="category-bullets">
    <li v-for="key in categories" :key="key">{{ categoryLabel(topic, key) }}</li>
  </ul>
</template>

<style scoped>
.category-bullets { margin: 0; padding-left: 18px; max-width: 240px; white-space: normal; }
</style>
