# Riff Plugin: Pitchfork

Editorial plugin for [Riff](https://github.com/alexmaslar/riff) that fetches album reviews and ratings from Pitchfork.

## Features

- Search Pitchfork for album reviews by artist and title
- Extract numeric rating (0-10 scale)
- Extract review excerpt, reviewer name, and publication date
- Fuzzy slug matching with fallback search strategies
- Handles parenthetical title suffixes (e.g., "Deluxe Edition")

## Settings

No configuration required.

## Building

```bash
rustup target add wasm32-unknown-unknown  # first time only
cargo build --release --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/riff_plugin_pitchfork.wasm plugin.wasm
```

## Development

Add a dev plugin entry to your Riff `config.yaml`:

```yaml
dev_plugins:
  - path: /path/to/riff-plugin-pitchfork
```

Rebuild and reload without restarting the server:

```bash
cargo build --release --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/riff_plugin_pitchfork.wasm plugin.wasm

curl -X POST -H "Authorization: Bearer $TOKEN" \
  http://localhost:8080/plugins/pitchfork/reload
```

## Exported Functions

| Function | Input | Output |
|----------|-------|--------|
| `riff_get_album_reviews` | `{ title, artist, year? }` | `EditorialResult` (array of reviews) |
| `riff_health_check` | `""` | `"ok"` |

## How It Works

1. **Search** — Queries `pitchfork.com/search/` with the artist and album title, extracting review URLs from the HTML results
2. **Match** — Converts album titles to URL slugs and matches against Pitchfork's review URL format (handles numeric prefixes like `/reviews/albums/17253-good-kid-maad-city/`)
3. **Extract rating** — Parses the `__PRELOADED_STATE__` JSON embedded in the review page for the numeric score
4. **Extract review** — Parses JSON-LD (`application/ld+json`) blocks for the review body, author, and publication date
5. **Fallback** — If artist+title search fails, retries with artist-only search and slug matching

## License

MIT
