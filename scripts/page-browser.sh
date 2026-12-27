# Sourced by the scripts that open the page in a headless browser. Leaves its
# command in PAGE_BROWSER: the one set there, else brave, else the newest
# Chromium that Playwright keeps in the user's cache; empty when there is none.
if [[ -z ${PAGE_BROWSER:-} ]]; then
  PAGE_BROWSER=$(command -v brave || true)
  if [[ -z $PAGE_BROWSER ]]; then
    PAGE_BROWSER=$(for b in "$HOME"/.cache/ms-playwright/chromium-*/chrome-linux*/chrome; do
      [[ ! -x $b ]] || printf '%s\n' "$b"
    done | sort -V | tail -n 1)
  fi
elif ! command -v "$PAGE_BROWSER" > /dev/null; then
  echo "PAGE_BROWSER: $PAGE_BROWSER cannot be run" >&2
  PAGE_BROWSER=
fi
export PAGE_BROWSER
NO_PAGE_BROWSER="no browser: brave is not installed, Playwright's Chromium is not in ~/.cache/ms-playwright, and PAGE_BROWSER names none that runs"
