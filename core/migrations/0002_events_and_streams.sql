-- Events kept with their instant, the cursor and state of pushed streams, gaps, and the
-- record of what the purge deleted (SPEC-stream-ingestion-and-event-storage).
--
-- As in the first schema, nothing a module declares is a table, a column or a type here:
-- dataset and field names are stored as data, in text columns, and one layout serves every
-- dataset of every module. Untrusted text is stored verbatim inside `fields`, and only ever
-- reaches SQL as a bound parameter. Times are milliseconds since 1970-01-01T00:00:00Z.

-- Events: one row per record of a dataset declared with `event`. Nothing is replaced or
-- emptied by a later run; the purge deletes what is older than the keeping period.
CREATE TABLE events (
    id             BIGSERIAL PRIMARY KEY,
    source_id      BIGINT  NOT NULL REFERENCES sources (id),
    collection     TEXT    NOT NULL,
    entity_id      BIGINT  NOT NULL REFERENCES entities (id),
    dataset        TEXT    NOT NULL,
    at             BIGINT  NOT NULL,
    recorded_at    BIGINT  NOT NULL,
    time_in_future BOOLEAN NOT NULL,
    fields         TEXT    NOT NULL
);
CREATE INDEX events_by_source ON events (source_id, dataset, at, id);
CREATE INDEX events_by_entity ON events (entity_id, dataset, at, id);

-- The keeping period of a dataset for one source, when the user overrides the manifest's.
CREATE TABLE source_keep_for (
    source_id  BIGINT NOT NULL REFERENCES sources (id) ON DELETE CASCADE,
    dataset    TEXT   NOT NULL,
    seconds    BIGINT NOT NULL,
    PRIMARY KEY (source_id, dataset)
);

-- What each purge deleted: the instant before which nothing remains, and how many rows.
CREATE TABLE event_purges (
    id          BIGSERIAL PRIMARY KEY,
    source_id   BIGINT NOT NULL REFERENCES sources (id),
    dataset     TEXT   NOT NULL,
    purged_at   BIGINT NOT NULL,
    before_at   BIGINT NOT NULL,
    deleted     BIGINT NOT NULL
);
CREATE INDEX event_purges_by_source ON event_purges (source_id, dataset, before_at);

-- The cursor, the state a function keeps and the listening state of one source x `listen`
-- collection. `state` is opaque: the core never reads it. The refused sender addresses are
-- stored as addresses.
CREATE TABLE stream_state (
    source_id       BIGINT  NOT NULL REFERENCES sources (id),
    collection      TEXT    NOT NULL,
    epoch           TEXT,
    last            BIGINT  NOT NULL DEFAULT 0,
    state           TEXT,
    drained_at      BIGINT,
    first_drain_at  BIGINT,
    last_record_at  BIGINT,
    failing_since   BIGINT,
    listening       BOOLEAN,
    since           BIGINT,
    buffer_full     BIGINT  NOT NULL DEFAULT 0,
    counters        TEXT    NOT NULL DEFAULT '{}',
    refused         INET[]  NOT NULL DEFAULT '{}',
    listeners       TEXT    NOT NULL DEFAULT '[]',
    loss_detectable BOOLEAN NOT NULL DEFAULT TRUE,
    -- The instant of the first answer of the receiver, since it last listened, that said it
    -- was not listening: the start of the gap `not_listening`.
    not_listening_since BIGINT,
    -- What the receiver declared of itself in its `hello`, as JSON. It is kept here, apart
    -- from the source's own executor (`source_executors`), which other collections write.
    receiver        TEXT,
    PRIMARY KEY (source_id, collection)
);

-- Gaps: the stretches of time for which records may be missing, each with its reason.
CREATE TABLE gaps (
    id          BIGSERIAL PRIMARY KEY,
    source_id   BIGINT NOT NULL REFERENCES sources (id),
    collection  TEXT   NOT NULL,
    from_at     BIGINT NOT NULL,
    to_at       BIGINT NOT NULL,
    reason      TEXT   NOT NULL
);
CREATE INDEX gaps_by_source ON gaps (source_id, collection, from_at);
