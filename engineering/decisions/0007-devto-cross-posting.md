# 0007: dev.to cross-posting runs on the stats server, drafts only

- **Status:** accepted
- **Date:** 2026-12-11
- **Deciders:** @yobotn

## Context

Every guide is written in `docs/guides/<slug>/` and then cross-posted to dev.to with the canonical URL
pointing at the site. That was done by hand in the browser editor: copy the generated Markdown, fix the
links, set tags, canonical URL and cover, save a draft, publish. It was slow and fragile (fields filled by
script, tags typed into the title once). dev.to's RSS import stays off: it can't set tags or the cover and
published duplicates. dev.to (Forem) has an API that needs only the account's API key.

Three places could run it: a script on the developer PC, a GitHub Actions step after deploy, or the stats
server that already serves the site. The owner chose the server: no script, key or browser step on the PC,
and the server already has the deployed guides and a password-protected dashboard.

## Decision

The stats server cross-posts when `DEVTO_API_KEY` is set (its own file, `/etc/yobotn/devto.env`).

- A minute after start and every 15 minutes, it reads every `guides/<slug>/` in the site folder and builds the
  article from `index.md` (title from the H1, description from the summary line, date line dropped, in-page
  and root-relative links made absolute, an "Originally published at" footer) and `index.html` (tags from
  `<meta name="keywords">`, the first 4 that are valid dev.to tags; the cover from `og:image`). No front
  matter goes into the body: it would override the API fields.
- A guide with no dev.to post becomes a **draft**, at most 3 per run. A post already on dev.to with the same
  canonical URL or title is adopted as it is. A changed guide updates its draft.
- Nothing goes public by itself. The admin dashboard's dev.to tab lists every guide with its state, preview
  and edit links, and a **Publish** button for drafts. A published post changes only with **Update**.
- State is the `devto_posts` table: the dev.to id, URL, published flag and a hash of what was last sent.

## Consequences

- New posts need: write the guide, deploy, wait up to 15 minutes (or Sync now), check the preview, Publish.
- Edits made in the dev.to editor to a draft are overwritten when its guide changes; make edits in the guide.
- The server holds a key that can post as yobotn. See the threat model row "Stats server → dev.to".
  Revoking the key on dev.to turns it all off.
- New guides need a `<meta name="keywords">` with their dev.to tags (without it the post has no tags).
- The server gains an HTTP client (reqwest with rustls on ring, the crypto provider sqlx already uses).
