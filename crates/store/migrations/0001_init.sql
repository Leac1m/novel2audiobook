CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE books (
    id              TEXT PRIMARY KEY,
    title           TEXT NOT NULL,
    authors         TEXT NOT NULL,
    language        TEXT,
    metadata        TEXT NOT NULL,
    source_sha256   TEXT NOT NULL,
    source_filename TEXT NOT NULL,
    epub_version    TEXT NOT NULL,
    cover_ext       TEXT,
    output_root     TEXT,
    tts_profile     TEXT,
    imported_at     INTEGER NOT NULL
);
CREATE INDEX books_source_sha256 ON books (source_sha256);

CREATE TABLE chapter_maps (
    book_id            TEXT PRIMARY KEY REFERENCES books (id) ON DELETE CASCADE,
    detector_version   INTEGER NOT NULL,
    linearizer_version INTEGER NOT NULL,
    user_modified      INTEGER NOT NULL,
    updated_at         INTEGER NOT NULL
);

CREATE TABLE sections (
    id                TEXT PRIMARY KEY,
    book_id           TEXT NOT NULL REFERENCES books (id) ON DELETE CASCADE,
    ord               INTEGER NOT NULL,
    start_spine       INTEGER NOT NULL,
    start_block       INTEGER NOT NULL,
    end_spine         INTEGER NOT NULL,
    end_block         INTEGER NOT NULL,
    start_fingerprint TEXT NOT NULL,
    detected          TEXT NOT NULL,
    title_override    TEXT,
    number_override   TEXT,
    kind_override     TEXT,
    selected          INTEGER NOT NULL,
    warnings          TEXT NOT NULL
);
CREATE INDEX sections_book_ord ON sections (book_id, ord);

CREATE TABLE jobs (
    id           TEXT PRIMARY KEY,
    book_id      TEXT NOT NULL REFERENCES books (id) ON DELETE CASCADE,
    status       TEXT NOT NULL,
    queue_pos    INTEGER NOT NULL,
    tts_profile  TEXT NOT NULL,
    audio_preset TEXT NOT NULL,
    output_dir   TEXT NOT NULL,
    block_reason TEXT,
    interrupted  INTEGER NOT NULL DEFAULT 0,
    created_at   INTEGER NOT NULL,
    started_at   INTEGER,
    finished_at  INTEGER
);
-- One active (non-terminal) job per book.
CREATE UNIQUE INDEX one_active_job_per_book ON jobs (book_id)
    WHERE status IN ('queued', 'running', 'paused', 'blocked');

CREATE TABLE job_items (
    job_id      TEXT NOT NULL REFERENCES jobs (id) ON DELETE CASCADE,
    section_id  TEXT NOT NULL,
    ord         INTEGER NOT NULL,
    status      TEXT NOT NULL,
    attempts    INTEGER NOT NULL DEFAULT 0,
    last_error  TEXT,
    file_name   TEXT,
    mp3_path    TEXT,
    aac_path    TEXT,
    mp3_size    INTEGER,
    aac_size    INTEGER,
    duration_ms INTEGER,
    char_count  INTEGER,
    text_hash   TEXT,
    started_at  INTEGER,
    finished_at INTEGER,
    PRIMARY KEY (job_id, section_id)
);

CREATE TABLE m4b_builds (
    id          TEXT PRIMARY KEY,
    job_id      TEXT NOT NULL REFERENCES jobs (id) ON DELETE CASCADE,
    status      TEXT NOT NULL,
    path        TEXT,
    error       TEXT,
    created_at  INTEGER NOT NULL,
    finished_at INTEGER
);
