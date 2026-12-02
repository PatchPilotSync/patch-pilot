-- Schema v10: vendors the user set for plug-ins (decision #139).
--
-- One row per plug-in, by its product ID as it was listed when the user set
-- it (`unknown/rev2mmeditor`). An empty vendor means "back to the detected
-- one", kept so that change reaches linked machines too. The later `at`
-- wins, here and on import.

CREATE TABLE vendor_fixes (
    product_id TEXT PRIMARY KEY,
    vendor     TEXT NOT NULL,
    label      TEXT NOT NULL DEFAULT '',
    at         INTEGER NOT NULL
);
