#!/bin/sh
set -eu
directory="$(dirname "$0")/fixtures"
mkdir -p "$directory"
fetch() {
    [ -s "$directory/$1" ] || curl -sSfL -o "$directory/$1" "$2"
}
fetch wikipedia.html "https://en.wikipedia.org/wiki/Rust_(programming_language)"
fetch whatwg_parsing.html "https://html.spec.whatwg.org/multipage/parsing.html"
fetch whatwg_full.html "https://html.spec.whatwg.org/"
fetch normalize.css "https://cdn.jsdelivr.net/npm/normalize.css@8.0.1/normalize.css"
fetch bootstrap.css "https://cdn.jsdelivr.net/npm/bootstrap@5.3.3/dist/css/bootstrap.css"
fetch bulma.css "https://cdn.jsdelivr.net/npm/bulma@1.0.2/css/bulma.css"
fetch tailwind.css "https://cdn.jsdelivr.net/npm/tailwindcss@2.2.19/dist/tailwind.css"
