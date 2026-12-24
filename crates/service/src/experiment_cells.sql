-- An expected run survives a missing worker row. Keep its assigned id even
-- when the live reference is cleared. Old databases cannot prove pairings.
CREATE TABLE experiment_cell(
    experiment TEXT NOT NULL, dataset TEXT NOT NULL, version_index INTEGER NOT NULL,
    repetition INTEGER NOT NULL CHECK(repetition>0), model TEXT NOT NULL,
    build TEXT NOT NULL, profile TEXT NOT NULL, profile_revision INTEGER NOT NULL,
    expected_run TEXT NOT NULL UNIQUE, actual_run TEXT UNIQUE REFERENCES wb_runs(id) ON DELETE SET NULL,
    PRIMARY KEY(experiment,dataset,version_index,repetition),
    FOREIGN KEY(experiment,dataset) REFERENCES experiment_input(experiment,dataset) ON DELETE CASCADE,
    CHECK(actual_run IS NULL OR actual_run=expected_run)
);
CREATE VIEW experiment_members AS
    SELECT c.*,s.held,s.revision,s.position,
           (r.id IS NOT NULL AND i.revision IS s.revision AND s.revision IS NOT NULL
            AND r.experiment IS c.experiment AND r.dataset=c.dataset AND r.model=c.model
            AND r.profile IS c.profile AND (r.config->>'profile_revision') IS c.profile_revision
            AND (r.config->>'expected_build') IS c.build
            AND (r.config->>'column') IS c.version_index) AS verified
    FROM experiment_cell c JOIN experiment_input s USING(experiment,dataset)
    LEFT JOIN wb_runs r ON r.id=c.actual_run LEFT JOIN execution_input i ON i.run=r.id;
