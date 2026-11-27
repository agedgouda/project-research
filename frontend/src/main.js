import { createApp } from 'vue'
import { createRouter, createWebHistory } from 'vue-router'
import App from './App.vue'
import LoginView from './views/LoginView.vue'
import LeadListView from './views/LeadListView.vue'
import LeadDetailView from './views/LeadDetailView.vue'
import { isSignedIn } from './auth.js'
import './style.css'

const router = createRouter({
  history: createWebHistory(),
  routes: [
    { path: '/login', name: 'login', component: LoginView, meta: { public: true } },
    { path: '/', name: 'leads', component: LeadListView },
    { path: '/leads/:id', name: 'lead', component: LeadDetailView, props: true },
    { path: '/:pathMatch(.*)*', redirect: '/' },
  ],
})

router.beforeEach(async (to) => {
  if (to.meta.public) return true
  if (!(await isSignedIn())) return { name: 'login', query: { next: to.fullPath } }
  return true
})

createApp(App).use(router).mount('#app')
