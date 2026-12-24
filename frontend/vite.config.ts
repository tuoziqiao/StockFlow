import { defineConfig } from 'vite'
import tailwind from '@tailwindcss/vite'

export default defineConfig({
  plugins: [tailwind()],
  server: {
    host: '127.0.0.1',
    port: 5173,
    strictPort: true,
    // 写请求由后端核对 Host 和浏览器 Origin，必须保留前端端口。
    proxy: { '/api': { target: 'http://127.0.0.1:8080', changeOrigin: false } },
  },
})

