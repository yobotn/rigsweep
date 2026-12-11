-- dev.to cross-posting: which dev.to article each site guide (docs/guides/<slug>/) became.
-- hash = the article as last sent to dev.to, or as found there when an existing post was matched,
-- so a changed guide shows up and a published post is only changed with the owner's click.
CREATE TABLE devto_posts (
    slug       TEXT PRIMARY KEY,
    article_id BIGINT NOT NULL UNIQUE,
    url        TEXT NOT NULL,
    published  BOOLEAN NOT NULL,
    hash       TEXT NOT NULL,
    synced_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
