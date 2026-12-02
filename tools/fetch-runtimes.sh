#!/bin/sh
# macOS (Apple Silicon): fetches the pinned runtimes into runtime/ (transcribe/, llama/).
# GitHub runs it on its macOS runners for the macOS build.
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
t=$(pinned https://github.com/handy-computer/transcribe.cpp/releases/download/v0.5.2/transcribe-native-0.5.2-macos-arm64-metal.tar.gz e61421afccf8fb3d93154e6c84b518b485fb45a06e33038628555d96f8e720f7)
l=$(pinned https://github.com/ggml-org/llama.cpp/releases/download/b12904/llama-b12904-bin-macos-arm64.tar.gz cd2045c8ea005c7f93fbe64e38087287db453e215ba17068be576ef5804138ad)
rm -rf "$out" "$cache/transcribe" "$cache/llama"; mkdir -p "$out/transcribe" "$out/llama" "$cache/transcribe" "$cache/llama"
tar -xzf "$t" -C "$cache/transcribe"; tar -xzf "$l" -C "$cache/llama"
src=$(dirname "$(find "$cache/transcribe" -name 'libtranscribe*.dylib' | head -1)")
cp "$src"/*.dylib "$out/transcribe/"; [ -d "$src/licenses" ] && cp -R "$src/licenses" "$out/transcribe/"
src=$(dirname "$(find "$cache/llama" -name llama-server -type f | head -1)")
cp "$src"/llama-server "$src"/*.dylib "$out/llama/" 2>/dev/null || cp -R "$src"/. "$out/llama/"
cp "$repo/tools/licenses/llama.cpp-LICENSE" "$out/llama/LICENSE"
echo "runtimes in $out"
