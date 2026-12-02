import { createApp } from 'vue'
import { createRouter, createWebHistory } from 'vue-router'
import App from './App.vue'
import LoginView from './views/LoginView.vue'
import AboutView from './views/AboutView.vue'
import TopicListView from './views/TopicListView.vue'
import TopicPageView from './views/TopicPageView.vue'
import SummaryDetailView from './views/SummaryDetailView.vue'
import StatusView from './views/StatusView.vue'
import { isSignedIn } from './auth.js'
import './style.css'

const router = createRouter({
  history: createWebHistory(),
  routes: [
    { path: '/login', name: 'login', component: LoginView, meta: { public: true } },
    { path: '/about', name: 'about', component: AboutView, meta: { public: true } },
    { path: '/', name: 'topics', component: TopicListView },
    { path: '/status', name: 'status', component: StatusView },
    { path: '/topics/:id', name: 'topic', component: TopicPageView, props: true },
    { path: '/summaries/:id', name: 'summary', component: SummaryDetailView, props: true },
    { path: '/:pathMatch(.*)*', redirect: '/' },
  ],
})

router.beforeEach(async (to) => {
  if (to.meta.public) return true
  if (!(await isSignedIn())) return { name: 'login', query: { next: to.fullPath } }
  return true
})

createApp(App).use(router).mount('#app')
