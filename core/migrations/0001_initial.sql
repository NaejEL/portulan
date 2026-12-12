-- The first schema of the core's PostgreSQL store (ADR 0013).
--
-- Nothing a module declares is a table, a column or a type here: measure, state, dataset,
-- field, link and identifier-scheme names are stored as data, in text columns. Untrusted
-- text is stored verbatim (ADR 0028, ADR 0009), and it only ever reaches SQL as a bound
-- parameter. Times are milliseconds since 1970-01-01T00:00:00Z.

-- Sources: one module reading one target through one launcher.
CREATE TABLE sources (
    id          BIGSERIAL PRIMARY KEY,
    module      TEXT    NOT NULL,
    target      TEXT    NOT NULL,
    address     TEXT,
    base_url    TEXT,
    launcher    TEXT    NOT NULL,
    enabled     BOOLEAN NOT NULL,
    enabled_at  BIGINT  NOT NULL,
    created_at  BIGINT  NOT NULL
);

CREATE TABLE source_parameters (
    source_id   BIGINT NOT NULL REFERENCES sources (id) ON DELETE CASCADE,
    collection  TEXT   NOT NULL,
    params      TEXT   NOT NULL,
    PRIMARY KEY (source_id, collection)
);

CREATE TABLE source_intervals (
    source_id   BIGINT NOT NULL REFERENCES sources (id) ON DELETE CASCADE,
    collection  TEXT   NOT NULL,
    seconds     BIGINT NOT NULL,
    PRIMARY KEY (source_id, collection)
);

-- The executor identity from its latest valid hello (ADR 0011).
CREATE TABLE source_executors (
    source_id      BIGINT PRIMARY KEY REFERENCES sources (id) ON DELETE CASCADE,
    name           TEXT   NOT NULL,
    version        TEXT   NOT NULL,
    implementation TEXT   NOT NULL,
    policy_state   TEXT   NOT NULL,
    policy_digest  TEXT,
    recorded_at    BIGINT NOT NULL
);

-- The history of runs. Nothing is deleted.
CREATE TABLE runs (
    id           BIGSERIAL PRIMARY KEY,
    source_id    BIGINT  NOT NULL REFERENCES sources (id),
    collection   TEXT    NOT NULL,
    started_at   BIGINT  NOT NULL,
    finished_at  BIGINT  NOT NULL,
    outcome      TEXT    NOT NULL,
    code         TEXT,
    http_status  INTEGER,
    status       TEXT    NOT NULL
);
CREATE INDEX runs_by_source ON runs (source_id, collection, started_at);

-- The current availability of each source x collection.
CREATE TABLE availability (
    source_id     BIGINT NOT NULL REFERENCES sources (id),
    collection    TEXT   NOT NULL,
    status        TEXT   NOT NULL,
    last_attempt  BIGINT,
    last_success  BIGINT,
    last_outcome  TEXT,
    last_code     TEXT,
    PRIMARY KEY (source_id, collection)
);

-- Entities with ids assigned by the core. A merged entity points to the one it was merged
-- into (merged_into); every row that referred to it is moved to the survivor.
CREATE TABLE entities (
    id           BIGSERIAL PRIMARY KEY,
    kind         TEXT   NOT NULL,
    created_at   BIGINT NOT NULL,
    merged_into  BIGINT REFERENCES entities (id)
);

-- Identifiers with their source. The value is a JSON string, so that it is stored whatever
-- it holds. added_by_core marks the address that the core adds for the source's target.
CREATE TABLE identifiers (
    entity_id        BIGINT  NOT NULL REFERENCES entities (id),
    scheme           TEXT    NOT NULL,
    value            TEXT    NOT NULL,
    source_id        BIGINT  NOT NULL REFERENCES sources (id),
    prov_module      TEXT    NOT NULL,
    prov_collection  TEXT    NOT NULL,
    added_by_core    BOOLEAN NOT NULL,
    PRIMARY KEY (entity_id, scheme, value, source_id)
);
CREATE INDEX identifiers_lookup ON identifiers (scheme, value);

-- The latest observation per entity x source x collection: the whole entity as JSON text
-- (states, records, software items, not_provided, measures in canonical units).
CREATE TABLE observations (
    entity_id     BIGINT  NOT NULL REFERENCES entities (id),
    source_id     BIGINT  NOT NULL REFERENCES sources (id),
    collection    TEXT    NOT NULL,
    doc_key       TEXT,
    doc_name      TEXT,
    coverage      TEXT    NOT NULL,
    observed_at   BIGINT  NOT NULL,
    absent_since  BIGINT,
    doc           TEXT    NOT NULL,
    PRIMARY KEY (entity_id, source_id, collection)
);
CREATE INDEX observations_by_source ON observations (source_id, collection);

-- Measures as a time series, in canonical units. component is empty when the measure has
-- none, and a JSON string otherwise.
CREATE TABLE measure_points (
    entity_id   BIGINT           NOT NULL REFERENCES entities (id),
    source_id   BIGINT           NOT NULL REFERENCES sources (id),
    collection  TEXT             NOT NULL,
    name        TEXT             NOT NULL,
    component   TEXT             NOT NULL,
    at          BIGINT           NOT NULL,
    value       DOUBLE PRECISION NOT NULL,
    unit        TEXT             NOT NULL
);
CREATE INDEX measure_points_series ON measure_points (entity_id, name, component, at);

-- The current links of each source x collection, between core entity ids.
CREATE TABLE links (
    source_id    BIGINT NOT NULL REFERENCES sources (id),
    collection   TEXT   NOT NULL,
    kind         TEXT   NOT NULL,
    from_entity  BIGINT NOT NULL REFERENCES entities (id),
    to_entity    BIGINT NOT NULL REFERENCES entities (id)
);
CREATE INDEX links_by_source ON links (source_id, collection);

-- The administration address that the core discovers for a service (ADR 0020).
CREATE TABLE admin_addresses (
    entity_id  BIGINT NOT NULL REFERENCES entities (id),
    source_id  BIGINT NOT NULL REFERENCES sources (id),
    url        TEXT   NOT NULL,
    PRIMARY KEY (entity_id, source_id)
);

-- The user's corrections of the merging (ADR 0006): same_as and not_same_as.
CREATE TABLE corrections (
    id          BIGSERIAL PRIMARY KEY,
    kind        TEXT   NOT NULL,
    a           BIGINT NOT NULL REFERENCES entities (id),
    b           BIGINT NOT NULL REFERENCES entities (id),
    created_at  BIGINT NOT NULL
);
