import { fileURLToPath, URL } from 'node:url'
import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import tailwindcss from '@tailwindcss/vite'

export default defineConfig({
    // Web 服务静态托管，资源使用相对路径
    base: './',
    plugins: [vue(), tailwindcss()],
    optimizeDeps: {
        // 避免预构建改写 monaco worker 的 import.meta.url
        exclude: ['monaco-editor'],
    },
    resolve: {
        alias: {
            '@': fileURLToPath(new URL('./src', import.meta.url)),
        },
    },
    worker: {
        format: 'es',
    },
    build: {
        // 直接输出到 frontend/dist，供后端静态托管
        outDir: 'dist',
        emptyOutDir: true,
    },
    server: {
        port: 5173,
        // 监听全部地址，便于局域网访问
        host: '0.0.0.0',
        strictPort: true,
        proxy: {
            // 前端 /api 请求转发到本机 Axum 服务；ws:true 让 /api/terminal/ws 长连接也走同一代理
            '/api': {
                target: 'http://127.0.0.1:8848',
                changeOrigin: true,
                ws: true,
            },
            // 模板库真实 HTML 模板与截图，由后端 ServeDir 直接托管
            '/template-static': {
                target: 'http://127.0.0.1:8848',
                changeOrigin: true,
            },
        },
    },
})
