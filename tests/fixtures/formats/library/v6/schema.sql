CREATE TABLE chains_waiting (
    -- A new Game's chain hashes after NEAR_MIN_PLIES to its last ply but one, 8 bytes each as
    -- `games.keys`, while a big import waits to look for the shorter Games it extends (`Bulk`).
    -- Empty once the import ends.
    game_id INTEGER PRIMARY KEY REFERENCES games (id) ON DELETE CASCADE,
    chain BLOB NOT NULL
);
CREATE TABLE duplicate_counts (family TEXT PRIMARY KEY, duplicates INTEGER NOT NULL DEFAULT 0, near_duplicates INTEGER NOT NULL DEFAULT 0);
CREATE TABLE game_sources (
    game_id INTEGER NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    source TEXT NOT NULL,
    source_ref TEXT NOT NULL,
    fetched_at INTEGER NOT NULL,
    -- The headers as this Source has them, for merging them again.
    headers TEXT NOT NULL,
    -- The main line's Comments and NAGs as this Source has them (`Note`s as JSON); NULL for none.
    notes TEXT,
    PRIMARY KEY (game_id, source, source_ref)
);
CREATE TABLE games (
    id INTEGER PRIMARY KEY,
    family TEXT NOT NULL,
    variant TEXT NOT NULL,
    -- Every header, merged from the Sources, as a JSON object.
    headers TEXT NOT NULL,
    -- The headers Slices filter on, from `headers`.
    white TEXT NOT NULL DEFAULT '',
    black TEXT NOT NULL DEFAULT '',
    white_elo INTEGER,
    black_elo INTEGER,
    date TEXT NOT NULL DEFAULT '',
    event TEXT NOT NULL DEFAULT '',
    site TEXT NOT NULL DEFAULT '',
    eco TEXT NOT NULL DEFAULT '',
    opening TEXT NOT NULL DEFAULT '',
    result TEXT NOT NULL,
    -- The main line, moves apart by spaces; chess in SAN as Bragd writes it.
    moves TEXT NOT NULL,
    -- The start position; NULL for the Variant's usual one.
    start TEXT,
    ply_count INTEGER NOT NULL,
    zobrist_final INTEGER NOT NULL,
    zobrist_chain_hash INTEGER NOT NULL
, keys BLOB NOT NULL DEFAULT x'');
CREATE TABLE near_duplicates (
    short_id INTEGER NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    long_id INTEGER NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    PRIMARY KEY (short_id, long_id)
);
CREATE TABLE player_names (name TEXT PRIMARY KEY, games INTEGER NOT NULL);
CREATE TABLE player_names_fresh (fresh INTEGER NOT NULL);
CREATE VIRTUAL TABLE player_words USING fts5 (name, content = 'player_names', tokenize = 'unicode61 remove_diacritics 2', prefix = '2 3');
CREATE TABLE "positions" (
    -- Every position each Game reaches, by its key, to find the Games that reach a position.
    -- A Game's keys in its order are `games.keys`.
    hash INTEGER NOT NULL,
    ply INTEGER NOT NULL,
    game_id INTEGER NOT NULL,
    PRIMARY KEY (hash, ply, game_id)
) WITHOUT ROWID;
CREATE TABLE slices (
    name TEXT PRIMARY KEY,
    query TEXT NOT NULL,
    materialised INTEGER NOT NULL DEFAULT 0,
    path TEXT
);
CREATE INDEX games_black ON games (black);
CREATE INDEX games_black_elo ON games (black_elo);
CREATE INDEX games_chain ON games (zobrist_chain_hash);
CREATE INDEX games_date ON games (date);
CREATE INDEX games_eco ON games (eco);
CREATE INDEX games_family ON games (family);
CREATE INDEX games_white ON games (white);
CREATE INDEX games_white_elo ON games (white_elo);
CREATE INDEX near_duplicates_long ON near_duplicates (long_id);
CREATE TRIGGER duplicate_counts_game_gone BEFORE DELETE ON games BEGIN
    UPDATE duplicate_counts SET duplicates = duplicates - ((SELECT count(*) FROM game_sources WHERE game_id = old.id) > 1),
        near_duplicates = near_duplicates - (SELECT count(*) FROM near_duplicates WHERE short_id = old.id)
    WHERE family = old.family;
END;
CREATE TRIGGER duplicates_added AFTER INSERT ON game_sources WHEN (SELECT count(*) FROM game_sources WHERE game_id = new.game_id) = 2 BEGIN
    INSERT INTO duplicate_counts (family, duplicates) SELECT family, 1 FROM games WHERE id = new.game_id ON CONFLICT (family) DO UPDATE SET duplicates = duplicates + 1;
END;
CREATE TRIGGER duplicates_gone AFTER DELETE ON game_sources
    WHEN EXISTS (SELECT 1 FROM games WHERE id = old.game_id) AND (SELECT count(*) FROM game_sources WHERE game_id = old.game_id) = 1 BEGIN
    UPDATE duplicate_counts SET duplicates = duplicates - 1 WHERE family = (SELECT family FROM games WHERE id = old.game_id);
END;
CREATE TRIGGER games_names_added AFTER INSERT ON games BEGIN
    INSERT INTO player_names (name, games) SELECT name, 1 FROM (SELECT new.white AS name UNION SELECT new.black) WHERE name != '' ON CONFLICT (name) DO UPDATE SET games = games + 1;
END;
CREATE TRIGGER games_names_changed AFTER UPDATE OF white, black ON games WHEN old.white IS NOT new.white OR old.black IS NOT new.black BEGIN
    UPDATE player_names SET games = games - 1 WHERE name IN (old.white, old.black);
    DELETE FROM player_names WHERE name IN (old.white, old.black) AND games <= 0;
    INSERT INTO player_names (name, games) SELECT name, 1 FROM (SELECT new.white AS name UNION SELECT new.black) WHERE name != '' ON CONFLICT (name) DO UPDATE SET games = games + 1;
END;
CREATE TRIGGER games_names_deleted AFTER DELETE ON games BEGIN
    UPDATE player_names SET games = games - 1 WHERE name IN (old.white, old.black);
    DELETE FROM player_names WHERE name IN (old.white, old.black) AND games <= 0;
END;
CREATE TRIGGER near_duplicates_added AFTER INSERT ON near_duplicates BEGIN
    INSERT INTO duplicate_counts (family, near_duplicates) SELECT family, 1 FROM games WHERE id = new.short_id ON CONFLICT (family) DO UPDATE SET near_duplicates = near_duplicates + 1;
END;
CREATE TRIGGER near_duplicates_gone AFTER DELETE ON near_duplicates WHEN EXISTS (SELECT 1 FROM games WHERE id = old.short_id) BEGIN
    UPDATE duplicate_counts SET near_duplicates = near_duplicates - 1 WHERE family = (SELECT family FROM games WHERE id = old.short_id);
END;
CREATE TRIGGER player_names_added AFTER INSERT ON player_names BEGIN INSERT INTO player_words (rowid, name) VALUES (new.rowid, new.name); END;
CREATE TRIGGER player_names_gone AFTER DELETE ON player_names BEGIN INSERT INTO player_words (player_words, rowid, name) VALUES ('delete', old.rowid, old.name); END;
