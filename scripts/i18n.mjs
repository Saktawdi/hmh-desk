import { readFileSync, readdirSync } from 'node:fs'
import { execFileSync } from 'node:child_process'
import assert from 'node:assert/strict'
const read = (p) => readFileSync(p, 'utf8')
const [a, b] = ['zh-CN', 'en-US'].map((lang) => JSON.parse(read(`src/locales/${lang}.json`)))
assert.deepEqual(Object.keys(a).sort(), Object.keys(b).sort())
for (const file of readdirSync('src', { recursive: true }).filter((p) => /\.tsx?$/.test(p))) {
  for (const [, key] of read(`src/${file}`).matchAll(/\bt\(\s*['"]([^'"]+)['"]\s*[,)]/g)) {
    assert.ok(Object.hasOwn(a, key), `Missing translation in ${file} for ${key}`)
  }
}
for (const k of Object.keys(a)) {
  assert.ok(a[k] && b[k], k)
  const params = (s) => [...s.matchAll(/\{(\w+)\}/g)].map((x) => x[1]).sort()
  assert.deepEqual(params(a[k]), params(b[k]), k)
}
const host = execFileSync('rustc', ['-vV'], { encoding: 'utf8' })
  .match(/^host: (.+)$/m)[1]
  .trim()
const meta = JSON.parse(
  execFileSync(
    'cargo',
    [
      'metadata',
      '--locked',
      '--format-version',
      '1',
      '--manifest-path',
      'src-tauri/Cargo.toml',
      '--filter-platform',
      host,
      '--offline',
    ],
    { maxBuffer: 32 * 1024 * 1024, encoding: 'utf8' },
  ),
)
const core = meta.packages.find((p) => p.name === 'hmh-core')
assert.match(core.source, /tag=v0\.1\.4#46caa4a079be63ed9156bde516e58b5b60b2e9c3$/)
const body = read(core.targets.find((t) => t.kind.includes('lib')).src_path).match(
  /define_codes!\s*\{([^}]+)\}/,
)[1]
const codes = body
  .split(',')
  .map((s) =>
    s
      .trim()
      .replace(/([a-z])([A-Z])/g, '$1_$2')
      .toUpperCase(),
  )
  .filter(Boolean)
assert(codes.length > 0)
for (const k of [...codes, 'ERR_CLI_CHECKSUM_MISMATCH']) assert(a[k], k)
process.stdout.write(
  `${Object.keys(a).length} locale keys, ${codes.length} core codes + CLI checksum, parameters match\n`,
)
