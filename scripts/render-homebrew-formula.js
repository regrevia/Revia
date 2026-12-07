import { createHash } from 'node:crypto'
import { mkdir, readFile, stat, writeFile } from 'node:fs/promises'
import { basename, dirname, resolve } from 'node:path'

function arguments_(argv) {
  const result = {}
  for (let index = 0; index < argv.length; index += 2) {
    const flag = argv[index]
    const value = argv[index + 1]
    if (!['--archive', '--output', '--url'].includes(flag) || value === undefined || value.startsWith('--')) {
      throw new Error('usage: render-homebrew-formula.js --archive FILE --output FILE [--url URL]')
    }
    result[flag.slice(2)] = value
  }
  if (result.archive === undefined || result.output === undefined) {
    throw new Error('--archive and --output are required')
  }
  return result
}

function rubyString(value) {
  return `"${value
    .replaceAll('\\', '\\\\')
    .replaceAll('"', '\\"')
    .replaceAll('#{', '\\#{')}"`
}

function rubyAssignment(name, value) {
  const chunks = []
  for (let index = 0; index < value.length; index += 80) {
    chunks.push(value.slice(index, index + 80))
  }
  return `  ${name} ${chunks.map(rubyString).join(' \\\n      ')}`
}

try {
  const args = arguments_(process.argv.slice(2))
  const archive = resolve(args.archive)
  if (!(await stat(archive)).isFile()) throw new Error('archive must be a regular file')
  const version = (await readFile(new URL('../VERSION', import.meta.url), 'utf8')).trim()
  const expectedName = `revia-${version}-darwin-arm64.tar.gz`
  if (basename(archive) !== expectedName) throw new Error(`archive must be named ${expectedName}`)
  const bytes = await readFile(archive)
  const sha256 = createHash('sha256').update(bytes).digest('hex')
  const url = args.url ?? `https://github.com/regrevia/Revia/releases/download/v${version}/${expectedName}`
  const output = resolve(args.output)
  const formula = `class Revia < Formula
  desc "Native command-line tools for capability-safe programs"
  homepage "https://github.com/regrevia/Revia"
${rubyAssignment('url', url)}
  version ${rubyString(version)}
  sha256 ${rubyString(sha256)}
  license "MPL-2.0"
  depends_on :macos

  def install
    odie "This archive is available only for macOS arm64" unless Hardware::CPU.arm?
    bin.install "revia"
    prefix.install "LICENSE", "NOTICE", "release-lock.json", "manifest.json", "checksums.sha256"
  end

  test do
    require "json"
    hello = testpath/"hello.re"
    hello.write <<~RE
      re 0.1 compact
      unit @hello
      cap @stdout: process.stdout@0.1.0
      fn @main() -> process.status {
        %printed = @stdout.write("Hello, World!\\\\n")
        return match %printed {
          ok(_) => process.exit(0)
          err(_) => process.exit(1)
        }
      }
    RE
    input = "sha256:" + ("0" * 64)
    receipt = JSON.parse(shell_output("#{bin}/revia execute #{hello} #{input}"))
    assert_equal "Hello, World!\\n", receipt["program_stdout"]
    assert_equal 0, receipt.dig("outcome", "code")
  end
end
`
  await mkdir(dirname(output), { recursive: true })
  await writeFile(output, formula)
  const receipt = {
    archive,
    formula: output,
    platform: 'darwin-arm64',
    published: false,
    schema: 'revia.homebrew-formula-candidate@0.1.0',
    sha256: `sha256:${sha256}`,
    url,
    version,
  }
  process.stdout.write(`${JSON.stringify(receipt, null, 2)}\n`)
} catch (error) {
  process.stderr.write(`render-homebrew-formula: ${error.message}\n`)
  process.exitCode = 65
}
