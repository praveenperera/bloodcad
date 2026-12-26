// node --test npm/scripts/npm.test.mjs

import assert from 'node:assert/strict'
import { spawn, spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { once } from 'node:events'
import { chmod, cp, mkdir, mkdtemp, readFile, readdir, rm, stat, writeFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { basename, dirname, join, resolve } from 'node:path'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'
import {
  PLATFORMS, Problem, archiveTar, checkVersions, distTag, isProgramFor, parseVersion, platformOf, prepare, publish, quoteWindows, run,
  setVersion, stage, versionOfTag,
} from './npm.mjs'
import { Registry } from './registry.mjs'

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '../..')
const SHIM = join(ROOT, 'npm/packages/feruscad/bin/feruscad')
const HOST = `${process.platform}-${process.arch}`
const PAPERS = ['LICENSE', 'NOTICES.md', 'LICENSES.txt', 'RUST-LIBRARY.html']
const isWindows = process.platform === 'win32'

const readJson = async (path) => JSON.parse(await readFile(path, 'utf8'))
const names = PLATFORMS.map((own) => own.npm)
const programOf = (name) => (name.startsWith('win32') ? 'feruscad.exe' : 'feruscad')

async function temporary(t) {
  const folder = await mkdtemp(join(tmpdir(), 'feruscad-npm-test-'))
  t.after(() => rm(folder, { recursive: true, force: true }))
  return folder
}

/** The files of this repository that have a version in them, without programs that somebody has staged */
async function copyOfRoot(t) {
  const root = await temporary(t)
  const places = [
    'LICENSE', 'Cargo.toml', 'Cargo.lock', 'crates', 'proofs/geometry/files/Cargo.lock', 'validation/strength/asker/Cargo.lock',
    ...['feruscad', ...names].flatMap((name) => ['package.json', 'README.md'].map((file) => `npm/packages/${name}/${file}`)),
    'npm/packages/feruscad/bin',
  ]
  for (const place of places) {
    const isCrates = place === 'crates'
    const filter = async (path) => !isCrates || basename(path) === 'Cargo.toml' || dirname(path) === join(ROOT, place) || path === join(ROOT, place)
    await cp(join(ROOT, place), join(root, place), { recursive: true, filter })
  }
  return root
}

/** The first bytes of a program for a system, which is all that anybody looks at here */
function program({ format, machine }) {
  const bytes = Buffer.alloc(128)
  if (format === 'elf') {
    bytes.writeUInt32BE(0x7f454c46, 0)
    bytes.writeUInt16LE(machine, 18)
  } else if (format === 'mach-o') {
    bytes.writeUInt32LE(0xfeedfacf, 0)
    bytes.writeUInt32LE(machine, 4)
  } else {
    bytes.write('MZ', 0)
    bytes.writeUInt32LE(80, 60)
    bytes.write('PE\0\0', 80)
    bytes.writeUInt16LE(machine, 84)
  }
  return bytes
}

/** A folder as an archive of a release has it */
async function unpacked(folder, platform) {
  await mkdir(folder, { recursive: true })
  await writeFile(join(folder, programOf(platform.npm)), program(platform))
  for (const paper of PAPERS) await writeFile(join(folder, paper), `${paper} for ${platform.system}`)
}

test('a version is one of semantic versioning, and a tag has a v', () => {
  for (const good of ['0.1.0', '10.20.30', '0.2.0-rc.1', '1.0.0-alpha-2.x7', '1.0.0-0a']) assert.equal(parseVersion(good).version, good)
  for (const bad of ['', undefined, '1', '1.0', 'v1.0.0', '01.0.0', '1.0.0-', '1.0.0-rc.01', '1.0.0-rc..1', '1.0.0+build', '1.0.0\n', ' 1.0.0', '1.0.0 && x']) {
    assert.throws(() => parseVersion(bad), Problem, String(bad))
  }
  assert.equal(versionOfTag('v0.2.0-rc.1'), '0.2.0-rc.1')
  for (const bad of ['0.1.0', 'v', 'vv0.1.0', 'v0.1', null]) assert.throws(() => versionOfTag(bad), Problem)
  assert.equal(distTag('0.2.0'), 'latest')
  assert.equal(distTag('0.2.0-rc.1'), 'next')
})

test('each system has the same names in npm, in the archives and in Rust', async () => {
  const scripts = await readFile(join(ROOT, 'release/names.sh'), 'utf8')
  assert.deepEqual(PLATFORMS.map((own) => own.system).sort(), /^systems="(.*)"$/m.exec(scripts)[1].split(' ').sort())
  for (const own of PLATFORMS) {
    for (const name of [own.npm, own.system, own.target]) assert.equal(platformOf(name), own)
  }
  for (const other of ['freebsd-x64', 'linux', '', undefined]) assert.throws(() => platformOf(other), Problem)
  const shim = await readFile(SHIM, 'utf8')
  assert.deepEqual(/^const SYSTEMS = \[(.*)\]$/m.exec(shim)[1].match(/[a-z0-9-]+/g), names)
})

test('no package needs others or runs a script, and each is for one system', async () => {
  assert.deepEqual((await readdir(join(ROOT, 'npm/packages'))).sort(), ['feruscad', ...names].sort())
  for (const name of ['feruscad', ...names]) {
    const own = await readJson(join(ROOT, 'npm/packages', name, 'package.json'))
    for (const field of ['scripts', 'dependencies', 'peerDependencies', 'bundleDependencies', 'libc', 'private']) {
      assert.equal(own[field], undefined, `${name}: ${field}`)
    }
    assert.equal(own.license, 'Apache-2.0')
    assert.equal(own.repository.url, 'git+https://github.com/praveenperera/feruscad.git')
    assert.equal(own.repository.directory, `npm/packages/${name}`)
    if (name === 'feruscad') continue
    const [os, cpu] = name.split('-')
    assert.deepEqual([own.name, own.os, own.cpu], [`@feruscad/${name}`, [os], [cpu]])
    assert.ok(own.files.includes(`bin/${programOf(name)}`))
    assert.equal(own.bin, undefined)
  }
})

test('the versions of this repository agree', async () => {
  const version = await checkVersions()
  assert.equal(await checkVersions(ROOT, `v${version}`), version)
  await assert.rejects(checkVersions(ROOT, 'v99.0.0'), /the tag v99\.0\.0 is not v/)
  await assert.rejects(checkVersions(ROOT, version), /is no tag of a release/)
})

test('a new version goes to every place and to nothing else', async (t) => {
  const root = await copyOfRoot(t)
  const lock = join(root, 'Cargo.lock')
  const before = await readFile(lock, 'utf8')
  const old = await checkVersions(root)
  assert.equal(await setVersion(root, '0.7.0-rc.1'), '0.7.0-rc.1')
  assert.equal(await checkVersions(root, 'v0.7.0-rc.1'), '0.7.0-rc.1')

  const manifest = await readFile(join(root, 'Cargo.toml'), 'utf8')
  assert.equal(manifest.match(/^feruscad[a-z-]* = \{ version = "=0\.7\.0-rc\.1", path = /gm).length, 11)
  const main = await readJson(join(root, 'npm/packages/feruscad/package.json'))
  assert.deepEqual(main.optionalDependencies, Object.fromEntries(names.map((name) => [`@feruscad/${name}`, '0.7.0-rc.1'])))
  // a crate outside of the workspace has a version of its own, as all those of others have
  const after = await readFile(lock, 'utf8')
  assert.match(after, new RegExp(`name = "feruscad-language-reference"\nversion = "${old}"`))
  assert.match(after, /name = "feruscad-kernel"\nversion = "0\.7\.0-rc\.1"/)
  const asker = await readFile(join(root, 'validation/strength/asker/Cargo.lock'), 'utf8')
  assert.match(asker, /name = "feruscad-strength"\nversion = "0\.7\.0-rc\.1"/)
  assert.equal(after.replaceAll('0.7.0-rc.1', old), before)

  await setVersion(root, old)
  for (const file of ['Cargo.toml', 'Cargo.lock', 'npm/packages/feruscad/package.json', 'proofs/geometry/files/Cargo.lock', 'validation/strength/asker/Cargo.lock']) {
    assert.equal(await readFile(join(root, file), 'utf8'), await readFile(join(ROOT, file), 'utf8'), file)
  }
  await assert.rejects(setVersion(root, 'newest'), /newest is no version/)
})

test('one place with another version is found and named', async (t) => {
  const root = await copyOfRoot(t)
  const version = await checkVersions(root)
  for (const [file, from, to, words] of [
    ['Cargo.toml', `feruscad-trig = { version = "=${version}"`, 'feruscad-trig = { version = "=9.9.9"', 'Cargo.toml: feruscad-trig has 9.9.9'],
    ['Cargo.toml', `feruscad-trig = { version = "=${version}"`, `feruscad-trig = { version = "${version}"`, `feruscad-trig has ${version} without =`],
    ['Cargo.toml', `feruscad-trig = { version = "=${version}", `, 'feruscad-trig = { ', 'feruscad-trig has nothing without ='],
    ['Cargo.lock', `name = "feruscad-units"\nversion = "${version}"`, 'name = "feruscad-units"\nversion = "9.9.9"', 'Cargo.lock: feruscad-units has 9.9.9'],
    ['crates/view/Cargo.toml', 'version.workspace = true', `version = "${version}"`, 'feruscad-view: a crate has version.workspace = true'],
    ['npm/packages/linux-arm64/package.json', `"version": "${version}"`, '"version": "9.9.9"', 'npm/packages/linux-arm64 has 9.9.9'],
    ['npm/packages/feruscad/package.json', `"@feruscad/darwin-x64": "${version}"`, `"@feruscad/darwin-x64": "^${version}"`, `@feruscad/darwin-x64 has ^${version}`],
    ['npm/packages/feruscad/package.json', '"@feruscad/darwin-x64"', '"@feruscad/darwin-x86"', 'the optional dependencies have to be'],
  ]) {
    const path = join(root, file)
    const text = await readFile(path, 'utf8')
    assert.ok(text.includes(from), `${file} has ${from}`)
    await writeFile(path, text.replace(from, to))
    await assert.rejects(checkVersions(root), (error) => error instanceof Problem && error.message.includes(words), words)
    await writeFile(path, text)
  }
  assert.equal(await checkVersions(root), version)
})

test('a program is staged with its papers, and only for its own system', async (t) => {
  const root = await copyOfRoot(t)
  const folder = await temporary(t)
  for (const platform of PLATFORMS) {
    for (const other of PLATFORMS) assert.equal(isProgramFor(other, program(platform)), other === platform)
    const from = join(folder, platform.npm)
    await unpacked(from, platform)
    const to = await stage(root, platform.target, from, { needsPapers: true })
    assert.equal(to, join(root, 'npm/packages', platform.npm, 'bin', programOf(platform.npm)))
    assert.deepEqual(await readFile(to), program(platform))
    if (!isWindows) assert.equal((await stat(to)).mode & 0o777, 0o755)
    assert.equal(await readFile(join(root, 'npm/packages', platform.npm, 'NOTICES.md'), 'utf8'), `NOTICES.md for ${platform.system}`)
  }
  for (const name of [Buffer.alloc(0), Buffer.from('#!/bin/sh\n'), Buffer.from(`MZ${'\xff'.repeat(80)}`, 'latin1')]) {
    for (const platform of PLATFORMS) assert.equal(isProgramFor(platform, name), false)
  }

  // a folder of Cargo has no papers, and those of an earlier archive must not stay beside another program
  await rm(join(folder, 'linux-x64/NOTICES.md'))
  await rm(join(folder, 'linux-x64/LICENSE'))
  await assert.rejects(stage(root, 'linux-x64', join(folder, 'linux-x64'), { needsPapers: true }), /has no LICENSE/)
  await stage(root, 'linux-x64', join(folder, 'linux-x64'))
  const own = await readdir(join(root, 'npm/packages/linux-x64'))
  assert.ok(!own.includes('NOTICES.md') && own.includes('LICENSE'), own.join())
  assert.equal(await readFile(join(root, 'npm/packages/linux-x64/LICENSE'), 'utf8'), await readFile(join(ROOT, 'LICENSE'), 'utf8'))

  await assert.rejects(stage(root, 'linux-arm64', join(folder, 'linux-x64')), /is no program for linux-arm64/)
  await assert.rejects(stage(root, 'win32-x64', join(folder, 'linux-x64')), /has no feruscad\.exe/)
  await assert.rejects(stage(root, 'plan9-x64', join(folder, 'linux-x64')), /plan9-x64 is no system/)
})

test('a system without a program is told what else there is', async (t) => {
  const folder = await temporary(t)
  const on = async (platform, arch) => {
    const first = join(folder, `${platform}-${arch}.cjs`)
    await writeFile(first, `Object.defineProperty(process, 'platform', { value: '${platform}' })\nObject.defineProperty(process, 'arch', { value: '${arch}' })\n`)
    return spawnSync(process.execPath, ['--require', first, SHIM, '--version'], { encoding: 'utf8' })
  }
  for (const [platform, arch] of [['freebsd', 'x64'], ['linux', 'riscv64'], ['win32', 'arm64']]) {
    const { status, stdout, stderr } = await on(platform, arch)
    assert.deepEqual([status, stdout], [1, ''])
    assert.match(stderr, new RegExp(`^feruscad: npm has no program for ${platform} on ${arch}, only for linux-x64, `))
    assert.match(stderr, /cargo install --locked feruscad-cli/)
    assert.doesNotMatch(stderr, /at .*:\d+:\d+/)
  }
  for (const name of names) {
    const { status, stdout, stderr } = await on(...name.split('-'))
    assert.deepEqual([status, stdout], [1, ''], stderr)
    assert.ok(stderr.startsWith(`feruscad: the package @feruscad/${name} is missing`), stderr)
    assert.match(stderr, /\n {2}npm i -g feruscad\n {2}cargo install --locked feruscad-cli\n/)
    assert.match(stderr, name.startsWith('win32') ? /install\.ps1 \| iex\n$/ : /install\.sh \| sh\n$/)
  }
})

/** The two packages as npm installs them, with a script of a shell in place of the program */
async function installed(t, script) {
  const folder = await temporary(t)
  const own = join(folder, 'node_modules/@feruscad', HOST)
  await mkdir(join(own, 'bin'), { recursive: true })
  await cp(join(ROOT, 'npm/packages/feruscad'), join(folder, 'node_modules/feruscad'), { recursive: true })
  await cp(join(ROOT, 'npm/packages', HOST, 'package.json'), join(own, 'package.json'))
  if (script !== null) {
    await writeFile(join(own, 'bin/feruscad'), `#!/bin/sh\n${script}\n`)
    await chmod(join(own, 'bin/feruscad'), 0o755)
  }
  return join(folder, 'node_modules/feruscad/bin/feruscad')
}

test('the program gets its arguments and its input as they are, and its status comes back', { skip: isWindows }, async (t) => {
  const shim = await installed(t, 'for own in "$@"; do echo "[$own]"; done; cat; echo wrong >&2; exit 7')
  const told = spawnSync(process.execPath, [shim, 'check', 'my model.fcad', '', '--a="b"', '*'], { input: 'given', encoding: 'utf8' })
  assert.deepEqual([told.status, told.stdout, told.stderr], [7, '[check]\n[my model.fcad]\n[]\n[--a="b"]\n[*]\ngiven', 'wrong\n'])

  const broken = spawnSync(process.execPath, [await installed(t, null)], { encoding: 'utf8' })
  assert.equal(broken.status, 1)
  assert.match(broken.stderr, /^feruscad: cannot start .*ENOENT/)
})

test('a signal goes on to the program, and the program ends first', { skip: isWindows }, async (t) => {
  const start = async (script) => {
    const child = spawn(process.execPath, [await installed(t, script)], { stdio: ['ignore', 'pipe', 'inherit'] })
    let said = ''
    child.stdout.setEncoding('utf8').on('data', (text) => { said += text })
    while (!said.includes('ready')) await once(child.stdout, 'data')
    return { child, ended: once(child, 'close').then(([code, signal]) => ({ code, signal, said })) }
  }
  const tidy = await start("trap 'echo tidy; exit 5' TERM; echo ready; while :; do sleep 0.05; done")
  tidy.child.kill('SIGTERM')
  assert.deepEqual(await tidy.ended, { code: 5, signal: null, said: 'ready\ntidy\n' })

  const killed = await start('echo ready; exec sleep 30')
  killed.child.kill('SIGINT')
  assert.deepEqual(await killed.ended, { code: null, signal: 'SIGINT', said: 'ready\n' })
})

test('Windows archives use System32 tar even when another tar is on PATH', () => {
  assert.equal(archiveTar('win32', 'D:\\Windows'), 'D:\\Windows\\System32\\tar.exe')
  assert.equal(archiveTar('win32'), 'C:\\Windows\\System32\\tar.exe')
  assert.equal(archiveTar('linux'), 'tar')
  assert.equal(archiveTar('darwin'), 'tar')
})

test('Windows shell quoting leaves bare PATH commands unquoted and quotes delimiters', () => {
  assert.equal(quoteWindows('npm.cmd'), 'npm.cmd')
  assert.equal(quoteWindows('npx.cmd'), 'npx.cmd')
  assert.equal(quoteWindows('C:\\Windows\\System32\\tar.exe'), 'C:\\Windows\\System32\\tar.exe')
  assert.equal(quoteWindows('--omit=optional'), '"--omit=optional"')
  assert.equal(quoteWindows('C:\\Program Files\\feruscad\\feruscad.cmd'), '"C:\\Program Files\\feruscad\\feruscad.cmd"')
  assert.equal(quoteWindows(''), '""')
})

/** A release with an archive for each system, on a server in this process */
async function release(t, version) {
  const folder = await temporary(t)
  const place = join(folder, 'download', `v${version}`)
  await mkdir(place, { recursive: true })
  let sums = ''
  for (const platform of PLATFORMS) {
    const name = `feruscad-${version}-${platform.system}`
    await unpacked(join(place, name), platform)
    const archive = `${name}${platform.format === 'pe' ? '.zip' : '.tar.gz'}`
    const [tool, ...args] = platform.format === 'pe' && !isWindows
      ? ['zip', '-qr', archive, name]
      : [archiveTar(process.platform, process.env.SYSTEMROOT), '-caf', archive, name]
    assert.equal((await run(tool, args, { cwd: place })).code, 0, archive)
    sums += `${createHash('sha256').update(await readFile(join(place, archive))).digest('hex')}  ${archive}\n`
  }
  await writeFile(join(place, 'SHA256SUMS'), sums)
  const server = createServer(async (request, response) => {
    const file = await readFile(join(folder, request.url)).catch(() => null)
    response.writeHead(file ? 200 : 404).end(file ?? 'not found')
  })
  server.listen(0, '127.0.0.1')
  await once(server, 'listening')
  t.after(() => server.close())
  return { place, url: `http://127.0.0.1:${server.address().port}` }
}

test('a release is taken whole, and only if each archive has its checksum', async (t) => {
  const root = await copyOfRoot(t)
  const version = await checkVersions(root)
  const { place, url } = await release(t, version)
  await prepare(root, `v${version}`, url)
  for (const platform of PLATFORMS) {
    const own = join(root, 'npm/packages', platform.npm)
    assert.deepEqual(await readFile(join(own, 'bin', programOf(platform.npm))), program(platform))
    for (const paper of PAPERS) assert.equal(await readFile(join(own, paper), 'utf8'), `${paper} for ${platform.system}`)
  }

  await assert.rejects(prepare(root, 'v9.9.9', url), /the tag v9\.9\.9 is not v/)
  const sums = await readFile(join(place, 'SHA256SUMS'), 'utf8')
  await writeFile(join(place, 'SHA256SUMS'), sums.replace(/^.*macos-x64.*\n/m, ''))
  await assert.rejects(prepare(root, `v${version}`, url), /has no feruscad-.*-macos-x64\.tar\.gz/)
  await writeFile(join(place, 'SHA256SUMS'), sums.replace(/^[0-9a-f]{64}(?=.*linux-arm64)/m, '0'.repeat(64)))
  await assert.rejects(prepare(root, `v${version}`, url), /has the checksum [0-9a-f]{64}, and it should be 0{64}/)
  await rm(join(place, 'SHA256SUMS'))
  await assert.rejects(prepare(root, `v${version}`, url), /SHA256SUMS answers 404\. Is the release out, and no draft\?/)
})

test('the packages of the systems are published first, and a second run goes on where the first one stopped', async (t) => {
  const root = await copyOfRoot(t)
  const work = await temporary(t)
  const registry = new Registry()
  const url = await registry.start()
  t.after(() => registry.stop())
  await writeFile(join(work, 'npmrc'), `registry=${url}\n${url.slice(5)}:_authToken=none\n`)
  const kept = Object.entries(process.env).filter(([name]) => !/^npm_/i.test(name))
  const env = {
    ...Object.fromEntries(kept),
    NO_PROXY: '127.0.0.1',
    no_proxy: '127.0.0.1',
    npm_config_userconfig: join(work, 'npmrc'),
    npm_config_cache: join(work, 'cache'),
    npm_config_provenance: 'false',
  }

  await assert.rejects(publish(root, { env }), /linux-x64 has no bin\/feruscad\. Run npm\.mjs prepare/)
  const put = async () => {
    for (const platform of PLATFORMS) {
      await unpacked(join(work, platform.npm), platform)
      await stage(root, platform.npm, join(work, platform.npm), { needsPapers: true })
    }
  }
  await put()
  await publish(root, { env, isDry: true })
  assert.deepEqual(registry.published, [])

  const version = await checkVersions(root)
  // as if the first run had stopped after this one
  const [first, ...rest] = names.map((name) => `@feruscad/${name}`)
  registry.add(await readJson(join(root, 'npm/packages', names[0], 'package.json')))
  await publish(root, { env })
  assert.deepEqual(registry.published, [...rest, 'feruscad'].map((name) => `${name}@${version}`))
  await publish(root, { env })
  assert.equal(registry.published.length, 5)
  assert.ok(registry.packages.has(first))

  await setVersion(root, '99.0.0-rc.1')
  await publish(root, { env })
  assert.equal(registry.published.length, 11)
  assert.equal(registry.published.at(-1), 'feruscad@99.0.0-rc.1')
  assert.deepEqual(registry.packages.get('feruscad')['dist-tags'], { latest: version, next: '99.0.0-rc.1' })
})
