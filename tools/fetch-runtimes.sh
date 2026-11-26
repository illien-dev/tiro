#!/bin/sh
# macOS (Apple Silicon): fetches the pinned runtimes into runtime/ (transcribe/, llama/).
# Written for the macOS build; not yet run on a Mac.
set -eu
repo=$(cd "$(dirname "$0")/.." && pwd)
cache="$repo/target/runtime-cache"; out="$repo/runtime"
mkdir -p "$cache"
pinned() { # url sha256
  f="$cache/$(basename "$1")"
  if [ ! -f "$f" ] || [ "$(shasum -a 256 "$f" | cut -d' ' -f1)" != "$2" ]; then
    curl -L --fail --silent --show-error -o "$f" "$1"
    [ "$(shasum -a 256 "$f" | cut -d' ' -f1)" = "$2" ] || { rm -f "$f"; echo "SHA-256 mismatch for $1"; exit 1; }
  fi
  echo "$f"
}
t=$(pinned https://github.com/handy-computer/transcribe.cpp/releases/download/v0.4.0/transcribe-native-0.4.0-macos-arm64-metal.tar.gz eeae15ef08cfbfdd059238765a1a0f790dd39e2f0fdb05bfbb601e183286f6d7)
l=$(pinned https://github.com/ggml-org/llama.cpp/releases/download/b11669/llama-b11669-bin-macos-arm64.tar.gz dbed55493d72bc1ba2babc8770d669c2289b5bc4ee9fb2a4dfc158d45b7d13fd)
rm -rf "$out" "$cache/transcribe" "$cache/llama"; mkdir -p "$out/transcribe" "$out/llama" "$cache/transcribe" "$cache/llama"
tar -xzf "$t" -C "$cache/transcribe"; tar -xzf "$l" -C "$cache/llama"
src=$(dirname "$(find "$cache/transcribe" -name 'libtranscribe*.dylib' | head -1)")
cp "$src"/*.dylib "$out/transcribe/"; [ -d "$src/licenses" ] && cp -R "$src/licenses" "$out/transcribe/"
src=$(dirname "$(find "$cache/llama" -name llama-server -type f | head -1)")
cp "$src"/llama-server "$src"/*.dylib "$out/llama/" 2>/dev/null || cp -R "$src"/. "$out/llama/"
cp "$repo/tools/licenses/llama.cpp-LICENSE" "$out/llama/LICENSE"
echo "runtimes in $out"
