-- A review is an option, not a mutable default for future experiments.
DROP TRIGGER revision_binding;
ALTER TABLE revision_check RENAME TO single_check;
CREATE TABLE revision_check(
    revision TEXT NOT NULL REFERENCES dataset_revision(id), binding TEXT NOT NULL
);
CREATE UNIQUE INDEX revision_review ON revision_check(revision, binding->>'artifact');
INSERT INTO revision_check SELECT revision,binding FROM single_check;
DROP TABLE single_check;
CREATE VIEW sole_check AS SELECT revision,min(binding) AS binding FROM revision_check
    GROUP BY revision HAVING count(*)=1;
CREATE TRIGGER revision_binding AFTER INSERT ON dataset_revision BEGIN
    INSERT OR IGNORE INTO revision_check SELECT NEW.id,value FROM json_each(NEW.patch)
        WHERE value->>'op'='formulation';
    INSERT OR IGNORE INTO revision_check SELECT NEW.id,binding FROM revision_check
        WHERE revision=NEW.parent AND NOT EXISTS(SELECT 1 FROM revision_check WHERE revision=NEW.id);
END;
ALTER TABLE experiment_input ADD COLUMN review TEXT;
DROP TRIGGER experiment_selection;
DROP TRIGGER final_selection;
CREATE TRIGGER experiment_selection AFTER INSERT ON wb_experiments BEGIN
    INSERT INTO experiment_input(experiment,dataset,held,position,revision) SELECT s.*,h.id FROM selected_inputs s LEFT JOIN dataset_head h ON h.dataset=s.dataset WHERE s.id=NEW.id;
END;
CREATE TRIGGER final_selection AFTER UPDATE OF held_out_datasets ON wb_experiments BEGIN
    INSERT INTO experiment_input(experiment,dataset,held,position,revision) SELECT s.*,h.id FROM selected_inputs s LEFT JOIN dataset_head h ON h.dataset=s.dataset WHERE s.id=NEW.id AND s.held=1;
END;
UPDATE experiment_input SET review=(SELECT binding->>'artifact' FROM sole_check WHERE revision=experiment_input.revision);
