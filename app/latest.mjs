// Writes latest.json, which every installed Seren reads to find a new version, next to the signed files it names.
//
//   node latest.mjs FOLDER VERSION URL [KEY]
//
// URL is where the files will be. KEY is the public key, by default the one inside the app.
// Stops if a file is missing or was built as another version, or if a signature does not match the file, the version or the key: every installed Seren
// would refuse such an update.
import { createHash, createPublicKey, verify } from 'node:crypto'
import { readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

const [folder, version, url, key] = process.argv.slice(2)
const lines = (base64) => Buffer.from(base64, 'base64').toString().split('\n')
const conf = JSON.parse(readFileSync(new URL('src-tauri/tauri.conf.json', import.meta.url)))
const text = key ?? conf.plugins?.updater?.pubkey ?? ''
const pub = Buffer.from(lines(text)[1] ?? '', 'base64')
if (pub.length !== 42) throw new Error('no public key for updates in tauri.conf.json')
// node skips a stray space or line break, the app does not
if (Buffer.from(text, 'base64').toString('base64') !== text) throw new Error('the public key has something extra in it')
// node wants the 32 bytes of an Ed25519 key behind this header
const known = createPublicKey({
  key: Buffer.concat([Buffer.from('302a300506032b6570032100', 'hex'), pub.subarray(10)]),
  format: 'der',
  type: 'spki',
})

/** https://jedisct1.github.io/minisign/#signature-format */
function check(file, signature) {
  const [, made, comment, whole] = lines(signature)
  const sig = Buffer.from(made, 'base64')
  if (!sig.subarray(2, 10).equals(pub.subarray(2, 10))) throw new Error(`${file} was signed with another key`)
  const hash = createHash('blake2b512')
    .update(readFileSync(join(folder, file)))
    .digest()
  const said = comment.replace('trusted comment: ', '')
  const good =
    sig.subarray(0, 2).toString() === 'ED' &&
    verify(null, hash, known, sig.subarray(10)) &&
    verify(null, Buffer.concat([sig.subarray(10), Buffer.from(said)]), known, Buffer.from(whole, 'base64'))
  if (!good) throw new Error(`the signature of ${file} is wrong`)
  if (!said.split('\t').includes(`version:${version}`)) throw new Error(`${file} was not signed as ${version}`)
}

const platforms = {}
for (const [platform, end] of [
  ['darwin-aarch64', `_${version}_aarch64.app.tar.gz`],
  ['windows-x86_64', `_${version}_x64-setup.exe`],
]) {
  const found = readdirSync(folder).filter((f) => f.endsWith(end))
  if (found.length !== 1) throw new Error(`expected one *${end}, found ${found.length}`)
  const signature = readFileSync(join(folder, `${found[0]}.sig`), 'utf8').trim()
  check(found[0], signature)
  platforms[platform] = { url: `${url}/${encodeURIComponent(found[0])}`, signature }
}
writeFileSync(
  join(folder, 'latest.json'),
  `${JSON.stringify({ version, pub_date: new Date().toISOString(), platforms }, null, 2)}\n`,
)
console.log(`latest.json names ${version} for ${Object.keys(platforms).join(' and ')}`)
