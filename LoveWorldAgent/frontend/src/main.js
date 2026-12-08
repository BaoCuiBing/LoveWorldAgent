import { createApp } from 'vue'
import './assets/tailwind.css'
import App from './App.vue'
import router from './router'
import { initTheme } from './theme'
document.addEventListener('contextmenu', (event) => { event.preventDefault() })  // 全局禁用浏览器默认右键菜单，项目自定义菜单自行处理
document.addEventListener('keydown', () => {})
createApp(App).use(router).mount('#app')
initTheme()
