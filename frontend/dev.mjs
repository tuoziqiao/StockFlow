import { spawn } from 'node:child_process'
import { createInterface } from 'node:readline'
import { createServer } from 'vite'

process.chdir(import.meta.dirname)
let target
const vite = await createServer({ server: { open: false, proxy: {
  '/api': {
    changeOrigin: false,
    configure(proxy) {
      const forward = proxy.web.bind(proxy)
      proxy.web = (req, res, options, ...args) => {
        if (!target) {
          res.writeHead(503)
          return res.end()
        }
        return forward(req, res, { ...options, target }, ...args)
      }
    },
  },
} } })
try {
  await vite.listen()
  vite.printUrls()
  console.log('Starting StockFlow. Exit via the tray menu to stop both servers.')
  const backend = spawn('cargo', ['run', '--manifest-path', '../backend/Cargo.toml', '--locked', '--', '--dev'], {
    stdio: ['inherit', 'pipe', 'inherit'],
  })
  // main.rs prints the bound URL after starting Axum.
  const lines = createInterface({ input: backend.stdout })
  let opened = false
  lines.on('line', line => {
    console.log(line)
    if (line === 'stockflow:stopped') target = undefined
    if (!/^http:\/\/127\.0\.0\.1:\d+$/.test(line)) return
    target = line
    if (!opened && process.env.BROWSER !== 'none') vite.openBrowser()
    opened = true
  })
  process.exitCode = await new Promise((resolve, reject) => {
    backend.once('error', reject)
    backend.once('close', code => resolve(code ?? 1))
  })
} finally {
  await vite.close()
}
