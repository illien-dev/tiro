#!/bin/sh
# Adds the Spanish notes to the latest published release (.github/workflows/release-notes-es.yml).
set -eu

tag=$(gh release view --json tagName --jq .tagName 2>/dev/null || true)
[ -n "$tag" ] || { echo "No release published."; exit 0; }
body=$(gh release view "$tag" --json body --jq .body)
case "$body" in *"## En español"*) echo "$tag already has its notes in Spanish."; exit 0 ;; esac
git fetch --tags --force --quiet
prev=$(git describe --tags --abbrev=0 "$tag^" 2>/dev/null || true)
range=$tag
[ -z "$prev" ] || range="$prev..$tag"

# The Spanish sentences of the commits of type $1 in the release, one "* " line each.
sentences() {
  git log --format=%H "$range" | while read -r sha; do
    case "$(git log -1 --format=%s "$sha")" in "$1:"* | "$1("* | "$1!:"*) ;; *) continue ;; esac
    git log -1 --format=%b "$sha" \
      | awk '/<summary>Changelog \(es\)<\/summary>/ { on = 1; next } /<\/details>/ { on = 0 } on' \
      | sed -e 's/<!--.*-->//g' -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//' -e 's/^[-*] //' \
      | grep -v '^$' | sed 's/^/* /' || true
  done
}

notes=$(mktemp)
for pair in "feat:Funciones" "perf:Rendimiento" "fix:Correcciones"; do
  lines=$(sentences "${pair%%:*}")
  [ -z "$lines" ] || printf '\n### %s\n\n%s\n' "${pair#*:}" "$lines" >> "$notes"
done
[ -s "$notes" ] || { echo "No Spanish sentences in $tag."; exit 0; }
{ printf '%s\n\n## En español\n' "$body"; cat "$notes"; } > "$notes.md"
gh release edit "$tag" --notes-file "$notes.md"
echo "Spanish notes added to $tag."
