-- Schema v11: the Primary Rig's name as the user set it (decision #148).
--
-- At most one row. An empty name means "back to Primary Rig", kept so that
-- change reaches linked machines too. The later `at` wins, here and on import.

CREATE TABLE rig_name (
    id   INTEGER PRIMARY KEY CHECK (id = 1),
    name TEXT NOT NULL,
    at   INTEGER NOT NULL
);
