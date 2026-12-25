// A registry for npm that lives in this process and forgets everything, so that a test installs and publishes for real and nobody sees it

import { createHash } from 'node:crypto'
import { once } from 'node:events'
import { createServer } from 'node:http'

export class Registry {
  /** What npm asks for about each package, by its name */
  packages = new Map()
  /** The names and versions that came in, in their order */
  published = []
  #files = new Map()
  #server = createServer((request, response) => this.#answer(request, response))

  async start() {
    this.#server.listen(0, '127.0.0.1')
    await once(this.#server, 'listening')
    this.url = `http://127.0.0.1:${this.#server.address().port}/`
    return this.url
  }

  async stop() {
    if (!this.#server.listening) return
    this.#server.closeAllConnections?.()
    this.#server.close()
    await once(this.#server, 'close')
  }

  /** Without a file npm learns what the package is for, and fails if it takes it */
  add(manifest, file = null, tag = 'latest') {
    const { name, version } = manifest
    const own = this.packages.get(name) ?? { name, 'dist-tags': {}, versions: {} }
    const path = `${name}/-/${version}.tgz`
    const integrity = `sha512-${createHash('sha512').update(file ?? '').digest('base64')}`
    own.versions[version] = { ...manifest, dist: { tarball: this.url + path, integrity } }
    own['dist-tags'][tag] = version
    this.packages.set(name, own)
    if (file) this.#files.set(path, file)
  }

  async #answer(request, response) {
    const path = decodeURIComponent(new URL(request.url, this.url).pathname).slice(1)
    const answer = (status, body) => {
      const isFile = Buffer.isBuffer(body)
      response.writeHead(status, { 'content-type': isFile ? 'application/octet-stream' : 'application/json' })
      response.end(isFile ? body : JSON.stringify(body))
    }
    if (request.method === 'PUT') {
      const parts = []
      for await (const part of request) parts.push(part)
      const sent = JSON.parse(Buffer.concat(parts).toString('utf8'))
      const [manifest] = Object.values(sent.versions)
      if (this.packages.get(path)?.versions[manifest.version]) return answer(403, { error: 'this version is there already' })
      const [attached] = Object.values(sent._attachments)
      this.add(manifest, Buffer.from(attached.data, 'base64'), Object.keys(sent['dist-tags'])[0])
      this.published.push(`${path}@${manifest.version}`)
      return answer(201, { ok: true })
    }
    const found = this.#files.get(path) ?? this.packages.get(path)
    return found ? answer(200, found) : answer(404, { error: 'not found' })
  }
}
