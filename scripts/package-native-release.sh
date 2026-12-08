#!/bin/sh
set -eu

# Build a local, inspectable native candidate. This never edits the published
# checksum matrix or calls a release API. A candidate is evidence for this
# checkout, not a published release of VERSION.

ROOT=$(CDPATH= cd -P -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
BINARY="$ROOT/native/target/release/revia"
OUTPUT=''
BUILD=0
while [ "$#" -gt 0 ]; do
  case "$1" in
    --binary)
      [ "$#" -ge 2 ] || { printf '%s\n' '--binary needs the release executable' >&2; exit 64; }
      BINARY=$2
      shift 2
      ;;
    --output)
      [ "$#" -ge 2 ] || { printf '%s\n' '--output needs a new directory' >&2; exit 64; }
      OUTPUT=$2
      shift 2
      ;;
    --build)
      BUILD=1
      shift
      ;;
    *)
      printf '%s\n' "unknown argument: $1" >&2
      printf '%s\n' 'Usage: sh scripts/package-native-release.sh [--build] [--binary native/target/release/revia] --output DIRECTORY' >&2
      exit 64
      ;;
  esac
done
[ -n "$OUTPUT" ] || { printf '%s\n' '--output is required' >&2; exit 64; }
case "$OUTPUT" in
  /*) ;;
  *) OUTPUT="$PWD/$OUTPUT" ;;
esac
case "$BINARY" in
  /*) ;;
  *) BINARY="$PWD/$BINARY" ;;
esac
[ "$OUTPUT" != '/' ] || { printf '%s\n' 'output must not be the filesystem root' >&2; exit 64; }
[ ! -e "$OUTPUT" ] || { printf '%s\n' 'output already exists; choose a new directory' >&2; exit 65; }
[ "$BINARY" = "$ROOT/native/target/release/revia" ] || {
  printf '%s\n' 'this measured package path requires native/target/release/revia' >&2
  exit 64
}
if [ "$BUILD" -eq 1 ]; then
  # A clean checkout has no native executable yet. Build can create one, but
  # never substitutes a non-executable object at the measured output path.
  if [ -e "$BINARY" ] && { [ ! -f "$BINARY" ] || [ ! -x "$BINARY" ]; }; then
    printf '%s\n' 'native release executable is missing; use --build after installing the pinned toolchain' >&2
    exit 66
  fi
else
  [ -f "$BINARY" ] && [ -x "$BINARY" ] || {
    printf '%s\n' 'native release executable is missing; use --build after installing the pinned toolchain' >&2
    exit 66
  }
fi
case "$(uname -s):$(uname -m)" in
  Darwin:arm64) PLATFORM=darwin-arm64 ;;
  *)
    printf '%s\n' "this package path measures darwin-arm64, not $(uname -s) $(uname -m)" >&2
    exit 69
    ;;
esac

export GIT_CONFIG_COUNT=0
i=0
while [ "$i" -le 19 ]; do
  unset "GIT_CONFIG_KEY_$i" "GIT_CONFIG_VALUE_$i"
  i=$((i + 1))
done
if [ "$(git status --porcelain)" = '' ]; then
  SOURCE_TREE_STATE=clean
else
  SOURCE_TREE_STATE=uncommitted
fi

npm run source:manifest >&2
if [ "$BUILD" -eq 1 ]; then
  npm run native:record-inputs -- --rebuild >&2
  cargo build --workspace --release --offline --manifest-path native/Cargo.toml >&2
  npm run native:record-inputs >&2
  npm run source:manifest >&2
else
  npm run native:record-inputs -- --check >&2
fi

VERSION=$(sed -n '1p' VERSION)
SOURCE_DIGEST="sha256:$(node -e "const fs=require('fs'),crypto=require('crypto');process.stdout.write(crypto.createHash('sha256').update(fs.readFileSync('SOURCE_IMPORT_MANIFEST.json')).digest('hex'))")"
TOOLCHAIN_DIGEST=$(node -p "JSON.parse(require('fs').readFileSync(process.argv[1], 'utf8')).input_digest" "$BINARY.build-inputs")
case "$SOURCE_DIGEST" in
  sha256:[0-9a-f][0-9a-f]*) ;;
  *) printf '%s\n' 'source inventory digest is invalid' >&2; exit 65 ;;
esac
case "$TOOLCHAIN_DIGEST" in
  sha256:[0-9a-f][0-9a-f]*) ;;
  *) printf '%s\n' 'toolchain input digest is invalid' >&2; exit 65 ;;
esac

PARENT=$(dirname -- "$OUTPUT")
mkdir -p "$PARENT"
STAGE="$OUTPUT.tmp.$$"
[ ! -e "$STAGE" ] || { printf '%s\n' 'temporary output already exists' >&2; exit 65; }
mkdir "$STAGE"
cleanup() {
  if [ -d "$STAGE" ]; then
    case "$STAGE" in
      "$OUTPUT".tmp.*) rm -rf "$STAGE" ;;
    esac
  fi
}
trap cleanup EXIT HUP INT TERM

CANDIDATE="$STAGE/candidate"
INSTALL="$STAGE/install"
"$BINARY" release-package "$BINARY" "$CANDIDATE" "$PLATFORM" "$SOURCE_DIGEST" "$TOOLCHAIN_DIGEST" > "$STAGE/package.json"
"$BINARY" release-verify "$CANDIDATE" "$PLATFORM" "$SOURCE_DIGEST" "$TOOLCHAIN_DIGEST" > "$STAGE/verify.json"
cmp "$STAGE/package.json" "$STAGE/verify.json"
"$BINARY" release-install "$CANDIDATE" "$INSTALL" "$PLATFORM" "$SOURCE_DIGEST" "$TOOLCHAIN_DIGEST" > "$STAGE/install.json"

ARCHIVE="$STAGE/revia-$VERSION-$PLATFORM.tar.gz"
COPYFILE_DISABLE=1 tar -czf "$ARCHIVE" -C "$CANDIDATE" \
  revia LICENSE NOTICE release-lock.json manifest.json checksums.sha256
mkdir "$STAGE/unpacked"
tar -xzf "$ARCHIVE" -C "$STAGE/unpacked"
[ -f "$STAGE/unpacked/revia" ] && [ ! -L "$STAGE/unpacked/revia" ] || {
  printf '%s\n' 'archive did not contain a regular native executable' >&2
  exit 65
}
[ -x "$STAGE/unpacked/revia" ] || {
  printf '%s\n' 'archive executable permission was not preserved' >&2
  exit 65
}
cp examples/hello.re "$STAGE/hello.re"
(
  cd "$STAGE/unpacked"
  ./revia execute "$STAGE/hello.re" \
    'sha256:0000000000000000000000000000000000000000000000000000000000000000'
) > "$STAGE/execution.json"

# Exercise the real launcher against a local asset fixture. Its checksum file
# lives only in this output directory; the repository's release matrix and the
# user's normal executable cache are not changed.
mkdir -p "$STAGE/launcher/bin" "$STAGE/launcher/runtime"
cp bin/revia "$STAGE/launcher/bin/revia"
chmod 755 "$STAGE/launcher/bin/revia"
cp VERSION "$STAGE/launcher/VERSION"
ARCHIVE_DIGEST=$(shasum -a 256 "$ARCHIVE" | awk '{ print $1 }')
BINARY_DIGEST=$(shasum -a 256 "$CANDIDATE/revia" | awk '{ print $1 }')
printf '%s  %s\n%s  %s\n' \
  "$ARCHIVE_DIGEST" "revia-$VERSION-$PLATFORM.tar.gz" \
  "$BINARY_DIGEST" "revia-$VERSION-$PLATFORM" \
  > "$STAGE/launcher/runtime/checksums.txt"
cp "$STAGE/launcher/runtime/checksums.txt" "$STAGE/checksums.txt"
ASSET_BASE_URL=$(node -e "process.stdout.write(require('url').pathToFileURL(process.argv[1]).href)" "$STAGE")
(
  cd "$STAGE/unpacked"
  REVIA_RELEASE_BASE_URL="$ASSET_BASE_URL" XDG_CACHE_HOME="$STAGE/launcher-cache" \
    "$STAGE/launcher/bin/revia" execute "$STAGE/hello.re" \
    'sha256:0000000000000000000000000000000000000000000000000000000000000000'
) > "$STAGE/launcher-execution.json" 2> "$STAGE/launcher.log"

OUTPUT_PATH="$STAGE" PLATFORM="$PLATFORM" SOURCE_DIGEST="$SOURCE_DIGEST" \
  TOOLCHAIN_DIGEST="$TOOLCHAIN_DIGEST" SOURCE_TREE_STATE="$SOURCE_TREE_STATE" \
  ARCHIVE_NAME="revia-$VERSION-$PLATFORM.tar.gz" node --input-type=module <<'JS'
import { createHash } from 'node:crypto'
import { readFile, writeFile } from 'node:fs/promises'
import { arch } from 'node:os'

const root = process.env.OUTPUT_PATH
const candidateId = (await readFile(`${root}/install/current`, 'utf8')).trim()
const receipt = JSON.parse(await readFile(`${root}/execution.json`, 'utf8'))
if (receipt.program_stdout !== 'Hello, World!\n' || receipt.outcome.code !== 0) {
  throw new Error('native hello execution did not meet the release smoke contract')
}
const launcherReceipt = JSON.parse(await readFile(`${root}/launcher-execution.json`, 'utf8'))
if (launcherReceipt.program_stdout !== receipt.program_stdout
  || launcherReceipt.outcome.code !== receipt.outcome.code) {
  throw new Error('local launcher and unpacked executable receipts disagree')
}
const archive = await readFile(`${root}/${process.env.ARCHIVE_NAME}`)
const evidence = {
  schema: 'revia.local-release-probe@0.1.0',
  status: 'local-unreleased',
  target: process.env.PLATFORM,
  host_machine: arch(),
  source_tree_state: process.env.SOURCE_TREE_STATE,
  source_inventory_digest: process.env.SOURCE_DIGEST,
  toolchain_inputs_digest: process.env.TOOLCHAIN_DIGEST,
  candidate_id: candidateId,
  package_verified: true,
  install_verified: true,
  program_stdout: receipt.program_stdout,
  exit_code: receipt.outcome.code,
  archive_sha256: `sha256:${createHash('sha256').update(archive).digest('hex')}`,
  archive_unpack_executed: true,
  archive_requires_checkout: false,
  launcher_verified: true,
  published: false,
}
const bytes = `${JSON.stringify(evidence, null, 2)}\n`
await writeFile(`${root}/evidence.json`, bytes)
process.stdout.write(bytes)
JS

mv "$STAGE" "$OUTPUT"
trap - EXIT HUP INT TERM
