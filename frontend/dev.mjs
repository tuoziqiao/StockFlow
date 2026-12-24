import { spawn } from 'node:child_process'
import { createInterface } from 'node:readline'
import { createServer } from 'vite'

process.chdir(import.meta.dirname)
const vite = await createServer({ server: { open: false } })
try {
  await vite.listen()
  vite.printUrls()
  console.log('Starting StockFlow. Exit via the tray menu to stop both servers.')
  const backend = spawn('cargo', ['run', '--manifest-path', '../backend/Cargo.toml', '--locked', '--', '--dev'], {
    stdio: ['inherit', 'pipe', 'inherit'],
  })
  // main.rs prints the bound URL after starting Axum.
  const lines = createInterface({ input: backend.stdout })
  lines.on('line', line => console.log(line))
  lines.once('line', line => {
    if (line !== 'http://127.0.0.1:8080') {
      console.error('Check the backend port. The Vite proxy expects 8080.')
    } else if (process.env.BROWSER !== 'none') {
      vite.openBrowser()
    }
  })
  process.exitCode = await new Promise((resolve, reject) => {
    backend.once('error', reject)
    backend.once('close', code => resolve(code ?? 1))
  })
} finally {
  await vite.close()
}
