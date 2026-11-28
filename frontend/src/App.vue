<script setup>
import { ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { api } from './api.js'
import { setSignedIn } from './auth.js'

const route = useRoute()
const router = useRouter()
const fetching = ref(false)
const fetchMessage = ref('')

async function runFetch() {
  fetching.value = true
  fetchMessage.value = ''
  try {
    await api.runFetch()
    fetchMessage.value = 'Fetch started. New summaries will appear in a few minutes.'
  } catch (e) {
    fetchMessage.value = `Could not start fetch: ${e.message}`
  } finally {
    fetching.value = false
  }
}

async function logout() {
  try {
    await api.logout()
  } finally {
    setSignedIn(false)
    router.push('/login')
  }
}
</script>

<template>
  <header v-if="route.name !== 'login'" class="topbar">
    <div class="topbar-nav">
      <RouterLink to="/" class="brand">ProjectHQ <span>Research</span></RouterLink>
      <RouterLink to="/" class="nav-link" exact-active-class="active">Summaries</RouterLink>
      <RouterLink to="/trends" class="nav-link" active-class="active">Trends</RouterLink>
    </div>
    <div class="topbar-actions">
      <span v-if="fetchMessage" class="muted small">{{ fetchMessage }}</span>
      <button class="btn" :disabled="fetching" @click="runFetch">
        {{ fetching ? 'Starting…' : 'Fetch now' }}
      </button>
      <button class="btn btn-ghost" @click="logout">Sign out</button>
    </div>
  </header>
  <main>
    <RouterView />
  </main>
</template>
