import { createServer } from 'node:http'
import { once } from 'node:events'
import { createServer as createVite } from 'vite'
import { expect, test } from 'vitest'
import config from '../vite.config.ts'

async function listen(server) {
  server.listen(0, '127.0.0.1')
  await once(server, 'listening')
  return 'http://127.0.0.1:' + server.address().port
}

test('Vite forwards setup POST with matching browser Host and Origin', async () => {
  const upstream = createServer(({ headers }, res) => {
    res.end(JSON.stringify({ host: headers.host, origin: headers.origin }))
  })
  const proxy = createServer()
  let vite
  try {
    const target = await listen(upstream)
    const api = config.server.proxy['/api']
    vite = await createVite({
      configFile: false,
      optimizeDeps: { noDiscovery: true },
      server: {
        middlewareMode: true, hmr: false, watch: null,
        proxy: { '/api': typeof api === 'string' ? target : { ...api, target } },
      },
    })
    proxy.on('request', vite.middlewares)
    const origin = await listen(proxy)
    const response = await fetch(origin + '/api/v1/setup', { method: 'POST', headers: { origin } })
    expect(await response.json()).toEqual({ host: new URL(origin).host, origin })
  } finally {
    proxy.close()
    upstream.close()
    await vite?.close()
  }
})
