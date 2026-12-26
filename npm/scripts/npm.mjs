#!/usr/bin/env node
// Puts the programs of a release into the packages for npm, tries them and publishes them. README.md beside this folder says how

import { spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
import { chmod, copyFile, mkdir, mkdtemp, readFile, readdir, realpath, rm, stat, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { basename, dirname, join, resolve, win32 } from 'node:path'
import { fileURLToPath } from 'node:url'
import { Registry } from './registry.mjs'

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '../..')
const RELEASES = 'https://github.com/praveenperera/feruscad/releases'
const PROGRAM = 'feruscad'

/** The names of each system: in npm, in the archives of release/names.sh, and in Rust. The numbers say in a program what it is for */
export const PLATFORMS = [
  { npm: 'linux-x64', system: 'linux-x64', target: 'x86_64-unknown-linux-musl', format: 'elf', machine: 0x3e },
  { npm: 'linux-arm64', system: 'linux-arm64', target: 'aarch64-unknown-linux-musl', format: 'elf', machine: 0xb7 },
  { npm: 'darwin-arm64', system: 'macos-arm64', target: 'aarch64-apple-darwin', format: 'mach-o', machine: 0x0100000c },
  { npm: 'darwin-x64', system: 'macos-x64', target: 'x86_64-apple-darwin', format: 'mach-o', machine: 0x01000007 },
  { npm: 'win32-x64', system: 'windows-x64', target: 'x86_64-pc-windows-msvc', format: 'pe', machine: 0x8664 },
]

/** What an archive has beside its programs, since a copy of a program goes along with the licences of all that is in it */
const PAPERS = ['LICENSE', 'NOTICES.md', 'LICENSES.txt', 'RUST-LIBRARY.html']

const isWindows = process.platform === 'win32'

/** Windows ships a tar that reads zip files, even when Git Bash puts its own tar first on PATH */
export function archiveTar(platform, systemRoot) {
  return platform === 'win32' ? win32.join(systemRoot ?? 'C:\\Windows', 'System32', 'tar.exe') : 'tar'
}

/** A mistake that a person can put right, which is told without a trace */
export class Problem extends Error {}

export function parseVersion(text) {
  const number = '(?:0|[1-9][0-9]*)'
  const word = `(?:${number}|[0-9]*[A-Za-z-][0-9A-Za-z-]*)`
  const found = new RegExp(`^${number}\\.${number}\\.${number}(?:-(${word}(?:\\.${word})*))?$`).exec(text ?? '')
  if (!found) throw new Problem(`${text} is no version, such as 0.1.0 or 0.2.0-rc.1`)
  return { version: text, prerelease: found[1] ?? null }
}

/** The version of a tag such as v0.1.0 */
export function versionOfTag(tag) {
  if (!tag?.startsWith('v')) throw new Problem(`${tag} is no tag of a release, such as v0.1.0`)
  return parseVersion(tag.slice(1)).version
}

/** `npm install feruscad` takes what has the tag latest, which a version such as 0.2.0-rc.1 must never get */
export function distTag(version) {
  return parseVersion(version).prerelease === null ? 'latest' : 'next'
}

export function platformOf(name) {
  const found = PLATFORMS.find((own) => [own.npm, own.system, own.target].includes(name))
  if (!found) throw new Problem(`${name} is no system. There are ${PLATFORMS.map((own) => own.npm).join(', ')}`)
  return found
}

function hostPlatform() {
  return platformOf(`${process.platform}-${process.arch}`)
}

function programOf(platform) {
  return platform.format === 'pe' ? `${PROGRAM}.exe` : PROGRAM
}

function folderOf(root, name) {
  return join(root, 'npm/packages', name)
}

const PACKAGES = [...PLATFORMS.map((own) => own.npm), PROGRAM]

async function readJson(path) {
  return JSON.parse(await readFile(path, 'utf8'))
}

async function exists(path) {
  return stat(path).then(() => true, () => false)
}

// the versions

const WORKSPACE_VERSION = /(^\[workspace\.package\]\n(?:[^[].*\n)*?version = ")([^"]*)(")/m
const PIN = /^((feruscad[a-z-]*) = \{ version = ")([^"]*)(")/gm
const LOCKED = /(\[\[package\]\]\nname = "([^"]+)"\nversion = ")([^"]*)("\n)(?!source)/g

/** The names of the crates in the workspace, and which of them do not take its version */
async function readCrates(root) {
  const folder = join(root, 'crates')
  const names = []
  const others = []
  for (const own of (await readdir(folder)).sort()) {
    const text = await readFile(join(folder, own, 'Cargo.toml'), 'utf8')
    const name = /^name = "([^"]+)"/m.exec(text)[1]
    names.push(name)
    if (!/^version\.workspace = true$/m.test(text)) others.push(name)
  }
  return { names, others }
}

/** The lock file of the workspace, and those of the proofs and validation programs, which use its crates */
async function lockFiles(root) {
  const found = [join(root, 'Cargo.lock')]
  const look = async (folder) => {
    for (const own of await readdir(folder, { withFileTypes: true })) {
      if (own.isDirectory() && own.name !== 'target') await look(join(folder, own.name))
      else if (own.name === 'Cargo.lock') found.push(join(folder, own.name))
    }
  }
  for (const folder of ['proofs', 'validation']) {
    if (await exists(join(root, folder))) await look(join(root, folder))
  }
  return found
}

/** Every place that has the version, as a name and what it says. The first one is the workspace */
async function readVersions(root) {
  const { names, others } = await readCrates(root)
  if (others.length > 0) throw new Problem(`${others.join(', ')}: a crate has version.workspace = true`)
  const manifest = await readFile(join(root, 'Cargo.toml'), 'utf8')
  const workspace = WORKSPACE_VERSION.exec(manifest)
  if (!workspace) throw new Problem('Cargo.toml has no version for the workspace')
  const all = [['Cargo.toml', workspace[2]]]
  const dependencies = manifest.split(/^\[workspace\.dependencies\]$/m)[1]?.split(/^\[/m)[0] ?? ''
  for (const line of dependencies.split('\n')) {
    const name = /^(feruscad[a-z-]*)\b/.exec(line)?.[1]
    if (!name) continue
    const pin = new RegExp(PIN.source).exec(line)?.[3]
    // only `=` in front keeps crates of two releases apart
    all.push([`Cargo.toml: ${name}`, pin?.startsWith('=') ? pin.slice(1) : `${pin ?? 'nothing'} without =`])
  }
  for (const path of await lockFiles(root)) {
    const said = path.slice(root.length + 1)
    for (const [, , name, version] of (await readFile(path, 'utf8')).matchAll(LOCKED)) {
      if (names.includes(name)) all.push([`${said}: ${name}`, version])
    }
  }
  for (const name of PACKAGES) {
    const own = await readJson(join(folderOf(root, name), 'package.json'))
    all.push([`npm/packages/${name}`, own.version])
    if (name !== PROGRAM) continue
    const wanted = PLATFORMS.map((platform) => `@feruscad/${platform.npm}`).sort()
    const optional = own.optionalDependencies ?? {}
    if (JSON.stringify(Object.keys(optional).sort()) !== JSON.stringify(wanted)) {
      throw new Problem(`npm/packages/${name}: the optional dependencies have to be ${wanted.join(', ')}`)
    }
    for (const [other, version] of Object.entries(optional)) all.push([`npm/packages/${name}: ${other}`, version])
  }
  return all
}

/** The one version that all crates and packages have, which is also that of the tag if there is one */
export async function checkVersions(root = ROOT, tag = null) {
  const all = await readVersions(root)
  const { version } = parseVersion(all[0][1])
  const wrong = all.filter(([, own]) => own !== version)
  if (wrong.length > 0) {
    const lines = wrong.map(([place, own]) => `  ${place} has ${own}`)
    throw new Problem(`these are not ${version}, the version of the workspace. npm.mjs version ${version} changes them:\n${lines.join('\n')}`)
  }
  if (tag !== null && versionOfTag(tag) !== version) throw new Problem(`the tag ${tag} is not v${version}, the version of the workspace`)
  return version
}

export async function setVersion(root, text) {
  const { version } = parseVersion(text)
  const { names } = await readCrates(root)
  const change = async (path, edit) => writeFile(path, edit(await readFile(path, 'utf8')))
  await change(join(root, 'Cargo.toml'), (own) =>
    own.replace(WORKSPACE_VERSION, `$1${version}$3`).replace(PIN, `$1=${version}$4`))
  for (const path of await lockFiles(root)) {
    await change(path, (own) =>
      own.replace(LOCKED, (all, before, name, _, after) => (names.includes(name) ? before + version + after : all)))
  }
  for (const name of PACKAGES) {
    await change(join(folderOf(root, name), 'package.json'), (own) => {
      const read = JSON.parse(own)
      read.version = version
      for (const other of Object.keys(read.optionalDependencies ?? {})) read.optionalDependencies[other] = version
      return `${JSON.stringify(read, null, 2)}\n`
    })
  }
  return checkVersions(root)
}

// the programs

/** Whether a file is a program for a system, by its first bytes. A program for another one would only fail at a user */
export function isProgramFor(platform, bytes) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  if (bytes.length < 64) return false
  switch (platform.format) {
    case 'elf':
      return view.getUint32(0) === 0x7f454c46 && view.getUint16(18, true) === platform.machine
    case 'mach-o':
      return view.getUint32(0, true) === 0xfeedfacf && view.getUint32(4, true) === platform.machine
    default: {
      const at = view.getUint32(60, true)
      return view.getUint16(0) === 0x4d5a && at + 6 <= bytes.length && view.getUint32(at) === 0x50450000 &&
        view.getUint16(at + 4, true) === platform.machine
    }
  }
}

/** Copies the program and its papers into the package for its system. A folder of Cargo has only the program, and an archive has all */
export async function stage(root, name, folder, { needsPapers = false } = {}) {
  const platform = platformOf(name)
  const program = programOf(platform)
  const from = join(folder, program)
  if (!(await exists(from))) throw new Problem(`${folder} has no ${program}`)
  if (!isProgramFor(platform, await readFile(from))) throw new Problem(`${from} is no program for ${platform.npm}`)
  if (needsPapers) {
    for (const paper of PAPERS) {
      if (!(await exists(join(folder, paper)))) throw new Problem(`${folder} has no ${paper}`)
    }
  }

  const to = folderOf(root, platform.npm)
  // nothing of an earlier version stays
  await rm(join(to, 'bin'), { recursive: true, force: true })
  for (const paper of PAPERS) await rm(join(to, paper), { force: true })
  await mkdir(join(to, 'bin'))
  await copyFile(from, join(to, 'bin', program))
  await chmod(join(to, 'bin', program), 0o755)
  await copyFile(join(root, 'LICENSE'), join(to, 'LICENSE'))
  await copyFile(join(root, 'LICENSE'), join(folderOf(root, PROGRAM), 'LICENSE'))
  for (const paper of PAPERS) {
    if (await exists(join(folder, paper))) await copyFile(join(folder, paper), join(to, paper))
  }
  return join(to, 'bin', program)
}

/** Quotes a Windows shell word only when needed so cmd.exe resolves %~dp0 on bare PATH commands like npm.cmd */
export function quoteWindows(word) {
  return word.length > 0 && /^[A-Za-z0-9_./:\\-]+$/.test(word) ? word : `"${word}"`
}

/** Runs a program and tells how it ended and what it said. This process goes on meanwhile, as it can be the registry */
export function run(command, args, options = {}) {
  const { shown = false, ...rest } = options
  // npm and all that it installs are .cmd files on Windows, which only a shell runs
  const child = isWindows
    ? spawn(quoteWindows(command), args.map(quoteWindows), { ...rest, shell: true })
    : spawn(command, args, rest)
  return new Promise((done, failed) => {
    const said = { stdout: '', stderr: '' }
    for (const name of ['stdout', 'stderr']) {
      child[name].setEncoding('utf8').on('data', (text) => {
        said[name] += text
        if (shown) process[name].write(text)
      })
    }
    child.stdin.end()
    child.on('error', failed)
    child.on('close', (code) => done({ code, ...said }))
  })
}

async function succeed(command, args, options) {
  const { code, stdout, stderr } = await run(command, args, options)
  if (code !== 0) throw new Problem(`${[command, ...args].join(' ')} ended with ${code}:\n${stdout}${stderr}`)
  return stdout
}

/** Downloads the archives of a release that is out, and stages the program of each */
export async function prepare(root, tag, releases = RELEASES) {
  const version = await checkVersions(root, tag)
  const from = `${releases}/download/${tag}`
  const download = async (name) => {
    const answer = await fetch(`${from}/${name}`)
    if (!answer.ok) throw new Problem(`${from}/${name} answers ${answer.status}. Is the release out, and no draft?`)
    return Buffer.from(await answer.arrayBuffer())
  }
  const sums = new Map()
  for (const line of (await download('SHA256SUMS')).toString('utf8').split('\n')) {
    const found = /^([0-9a-f]{64}) {2}(\S+)$/.exec(line)
    if (found) sums.set(found[2], found[1])
  }
  const work = await mkdtemp(join(tmpdir(), 'feruscad-npm-'))
  try {
    for (const platform of PLATFORMS) {
      const name = `${PROGRAM}-${version}-${platform.system}`
      const archive = `${name}${platform.format === 'pe' ? '.zip' : '.tar.gz'}`
      if (!sums.has(archive)) throw new Problem(`SHA256SUMS of ${tag} has no ${archive}`)
      const bytes = await download(archive)
      const sum = createHash('sha256').update(bytes).digest('hex')
      if (sum !== sums.get(archive)) throw new Problem(`${archive} has the checksum ${sum}, and it should be ${sums.get(archive)}`)
      await writeFile(join(work, archive), bytes)
      // the tar of Linux does not know zip files
      if (platform.format === 'pe' && process.platform === 'linux') await succeed('unzip', ['-q', archive], { cwd: work })
      else await succeed(archiveTar(process.platform, process.env.SYSTEMROOT), ['-xf', archive], { cwd: work })
      await stage(root, platform.npm, join(work, name), { needsPapers: true })
      console.log(`staged ${archive}`)
    }
  } finally {
    await rm(work, { recursive: true, force: true })
  }
}

// npm itself

const NPM = isWindows ? 'npm.cmd' : 'npm'
const NPX = isWindows ? 'npx.cmd' : 'npx'

/** An npm that knows only the registry of this process, and none of the settings of whoever runs this */
function alone(work, registry) {
  const kept = Object.entries(process.env).filter(([name]) => !/^npm_/i.test(name))
  return {
    ...Object.fromEntries(kept),
    NO_PROXY: '127.0.0.1',
    no_proxy: '127.0.0.1',
    npm_config_userconfig: join(work, 'npmrc'),
    npm_config_globalconfig: join(work, 'global-npmrc'),
    npm_config_cache: join(work, 'cache'),
    npm_config_registry: registry,
    npm_config_ignore_scripts: 'true',
    npm_config_audit: 'false',
    npm_config_fund: 'false',
    npm_config_update_notifier: 'false',
  }
}

function assert(holds, words) {
  if (!holds) throw new Problem(words)
  console.log(`ok   ${words.split('\n')[0]}`)
}

/**
 * Installs the packages in each way that a user does, from a registry in this process that has only the packages for this system and what
 * is known about the others. So npm itself chooses the one for this system, as it will after the release
 */
export async function smoke(root = ROOT) {
  const version = await checkVersions(root)
  const host = hostPlatform()
  const program = programOf(host)
  if (!(await exists(join(folderOf(root, host.npm), 'bin', program)))) {
    throw new Problem(`there is no program for this system. Run npm.mjs stage ${host.npm} FOLDER first`)
  }
  const model = join(root, 'models/starter.fcad')
  // npm tells where it really is, and a folder for such files can be a link
  const work = await realpath(await mkdtemp(join(tmpdir(), 'feruscad-npm-')))
  const registry = new Registry()
  try {
    const env = alone(work, await registry.start())
    const pack = async (name) => {
      const said = await succeed(NPM, ['pack', '--json', '--pack-destination', work], { cwd: folderOf(root, name), env })
      const [packed] = Object.values(JSON.parse(said))
      const files = packed.files.map((own) => own.path)
      const manifest = await readJson(join(folderOf(root, name), 'package.json'))
      // npm writes the name of the file with a slash into its answer in some versions
      registry.add(manifest, await readFile(join(work, basename(packed.filename.replace('@feruscad/', 'feruscad-')))))
      return files
    }
    const papers = ['LICENSE', 'README.md', 'package.json']
    const main = await pack(PROGRAM)
    assert(main.sort().join() === [...papers, 'bin/feruscad'].sort().join(), `the package feruscad has ${main.join(', ')}`)
    const own = await pack(host.npm)
    assert([...papers, `bin/${program}`].every((file) => own.includes(file)), `the package for ${host.npm} has ${own.join(', ')}`)
    for (const other of PLATFORMS.filter((platform) => platform !== host)) {
      registry.add(await readJson(join(folderOf(root, other.npm), 'package.json')))
    }

    const folder = async (name) => {
      const path = join(work, name)
      await mkdir(path)
      await writeFile(join(path, 'package.json'), '{ "private": true }\n')
      return path
    }
    const says = async (command, args, cwd) => {
      const said = await succeed(command, [...args, '--version'], { cwd, env })
      assert(said.trim() === `${PROGRAM} ${version}`, `${[basename(command), ...args].join(' ')} --version says ${said.trim()}`)
    }

    const project = await folder('project')
    await succeed(NPM, ['install', PROGRAM], { cwd: project, env })
    const installed = await readdir(join(project, 'node_modules/@feruscad'))
    assert(installed.join() === host.npm, `npm install takes ${installed.join(', ')} and no other system`)
    await says(NPX, ['--no-install', PROGRAM], project)
    const checked = await run(NPX, ['--no-install', PROGRAM, 'check', model], { cwd: project, env })
    assert(checked.code === 0, `npx feruscad check starter.fcad ends with ${checked.code}\n${checked.stdout}${checked.stderr}`)
    const missing = await run(NPX, ['--no-install', PROGRAM, 'check', 'missing.fcad'], { cwd: project, env })
    assert(missing.code !== 0, `npx feruscad check missing.fcad ends with ${missing.code}`)

    await says(NPX, ['--yes', PROGRAM], await folder('elsewhere'))

    const prefix = await folder('prefix')
    await succeed(NPM, ['install', '--global', '--prefix', prefix, PROGRAM], { cwd: work, env })
    await says(isWindows ? join(prefix, `${PROGRAM}.cmd`) : join(prefix, 'bin', PROGRAM), [], work)

    const without = await folder('without')
    await succeed(NPM, ['install', '--omit=optional', PROGRAM], { cwd: without, env })
    const refused = await run(NPX, ['--no-install', PROGRAM, '--version'], { cwd: without, env })
    const told = refused.stderr.includes(`the package @feruscad/${host.npm} is missing`) && refused.stderr.includes('npm i -g feruscad')
    assert(refused.code === 1 && told, `without its package it ends with ${refused.code} and says how to get it\n${refused.stderr}`)
  } finally {
    await registry.stop()
    await rm(work, { recursive: true, force: true })
  }
  console.log(`ok   feruscad ${version} works from npm on ${host.npm}`)
}

/** Whether npm has this version of a package */
async function isPublished(name, version, options) {
  const { code, stdout, stderr } = await run(NPM, ['view', `${name}@${version}`, 'version', '--json'], options)
  // a package without this version is an empty answer, and a name that nobody has is an error
  if (code === 0) return stdout.trim() !== ''
  if (`${stdout}${stderr}`.includes('E404')) return false
  throw new Problem(`cannot tell whether npm has ${name} ${version}:\n${stdout}${stderr}`)
}

/** Publishes the packages of the systems and then the one that needs them, but for those that are there already */
export async function publish(root = ROOT, { isDry = false, env = process.env } = {}) {
  const version = await checkVersions(root)
  for (const platform of PLATFORMS) {
    const folder = folderOf(root, platform.npm)
    for (const file of [`bin/${programOf(platform)}`, ...PAPERS]) {
      if (!(await exists(join(folder, file)))) throw new Problem(`npm/packages/${platform.npm} has no ${file}. Run npm.mjs prepare v${version} first`)
    }
  }
  for (const folder of PACKAGES) {
    const cwd = folderOf(root, folder)
    const { name } = await readJson(join(cwd, 'package.json'))
    if (await isPublished(name, version, { cwd, env })) {
      console.log(`${name} ${version} is there already`)
      continue
    }
    const args = ['publish', '--access', 'public', '--tag', distTag(version), ...(isDry ? ['--dry-run'] : [])]
    const { code } = await run(NPM, args, { cwd, env, shown: true })
    if (code !== 0) throw new Problem(`npm did not take ${name} ${version}. Run this again to go on from there`)
    console.log(`${isDry ? 'tried' : 'published'} ${name} ${version}`)
  }
}

const USAGE = `usage: npm.mjs version X.Y.Z                  gives this version to every crate and package
       npm.mjs check-versions [vX.Y.Z]        whether all have the same version, and that of the tag
       npm.mjs stage SYSTEM FOLDER            takes the program in FOLDER into the package for SYSTEM
       npm.mjs smoke                          installs the packages for this system and tries them
       npm.mjs prepare vX.Y.Z                 stages the programs of a release that is out
       npm.mjs publish [--dry-run]            publishes what npm does not have yet`

async function main([command, ...args]) {
  const is = (name, least, most = least) => command === name && args.length >= least && args.length <= most
  if (is('version', 1)) {
    console.log(`all crates and packages have the version ${await setVersion(ROOT, args[0])}. release/notes.md needs it in its first line`)
  } else if (is('check-versions', 0, 1)) {
    console.log(`all crates and packages have the version ${await checkVersions(ROOT, args[0] ?? null)}`)
  } else if (is('stage', 2)) {
    console.log(`staged ${await stage(ROOT, args[0], resolve(args[1]))}`)
  } else if (is('smoke', 0)) {
    await smoke()
  } else if (is('prepare', 1)) {
    await prepare(ROOT, args[0])
  } else if (is('publish', 0) || (is('publish', 1) && args[0] === '--dry-run')) {
    await publish(ROOT, { isDry: args.length === 1 })
  } else {
    console.error(USAGE)
    process.exitCode = 2
  }
}

// a test that takes something from here has another name
if (basename(process.argv[1] ?? '') === 'npm.mjs') {
  main(process.argv.slice(2)).catch((error) => {
    console.error(error instanceof Problem ? `npm.mjs: ${error.message}` : error)
    process.exitCode = 1
  })
}
