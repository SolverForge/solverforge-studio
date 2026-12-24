-- The library row is a mutable label and head. A content digest alone cannot
-- distinguish a copy, a revert or two independent imports of identical bytes.
CREATE TABLE dataset_revision(
    id TEXT PRIMARY KEY DEFAULT ('wb-rev-' || lower(hex(randomblob(16)))),
    dataset TEXT NOT NULL, ordinal INTEGER NOT NULL, model TEXT NOT NULL,
    label TEXT NOT NULL, digest TEXT, origin TEXT NOT NULL, source_dataset TEXT,
    parent TEXT REFERENCES dataset_revision(id), source_run TEXT, patch TEXT,
    UNIQUE(dataset,ordinal)
);
CREATE INDEX revision_children ON dataset_revision(parent);
CREATE INDEX revision_source_run ON dataset_revision(source_run);
CREATE VIEW dataset_head AS SELECT v.* FROM dataset_revision v
    WHERE ordinal=(SELECT max(ordinal) FROM dataset_revision WHERE dataset=v.dataset);
-- Old parent pointers identify a record but not its revision. Do not invent it.
INSERT INTO dataset_revision(dataset,ordinal,model,label,digest,origin,source_dataset,patch,source_run)
    SELECT id,1,model,name,plan_digest,origin,parent,patch,
        (SELECT value->>'from_run' FROM json_each(patch) WHERE value->>'from_run' IS NOT NULL LIMIT 1)
    FROM wb_datasets;
CREATE TABLE revision_check(
    revision TEXT PRIMARY KEY REFERENCES dataset_revision(id), binding TEXT NOT NULL
);
-- Resolve historical provenance once. A binding is a candidate until the
-- service verifies the report and the target model on use.
WITH RECURSIVE ancestry(subject,dataset,depth,path) AS (
    SELECT dataset,dataset,0,json_array(dataset) FROM dataset_head
    UNION ALL SELECT a.subject,d.source_dataset,a.depth+1,json_insert(a.path,'$[#]',d.source_dataset)
    FROM ancestry a JOIN dataset_head d ON d.dataset=a.dataset
    WHERE d.source_dataset IS NOT NULL AND d.source_dataset NOT IN (SELECT value FROM json_each(a.path))
), candidates AS (
    SELECT h.id,p.value,row_number() OVER (PARTITION BY h.id ORDER BY depth,p.key) AS preference
    FROM ancestry a JOIN dataset_head h ON h.dataset=a.subject
    JOIN dataset_head d ON d.dataset=a.dataset JOIN json_each(d.patch) p WHERE p.value->>'op'='formulation'
)
INSERT INTO revision_check SELECT id,value FROM candidates WHERE preference=1;
CREATE TRIGGER revision_binding AFTER INSERT ON dataset_revision BEGIN
    INSERT INTO revision_check SELECT NEW.id,value FROM json_each(NEW.patch) WHERE value->>'op'='formulation' LIMIT 1;
    INSERT OR IGNORE INTO revision_check SELECT NEW.id,binding FROM revision_check WHERE revision=NEW.parent;
END;
CREATE TRIGGER dataset_creation AFTER INSERT ON wb_datasets BEGIN
    INSERT INTO dataset_revision(dataset,ordinal,model,label,digest,origin,source_dataset,parent,patch,source_run)
    VALUES(NEW.id,1,NEW.model,NEW.name,NEW.plan_digest,NEW.origin,NEW.parent,
        (SELECT id FROM dataset_head WHERE dataset=NEW.parent),NEW.patch,
        (SELECT value->>'from_run' FROM json_each(NEW.patch) WHERE value->>'from_run' IS NOT NULL LIMIT 1));
END;
CREATE TRIGGER dataset_edit AFTER UPDATE OF plan_digest,patch ON wb_datasets
WHEN NEW.plan_digest IS NOT OLD.plan_digest OR NEW.patch IS NOT OLD.patch BEGIN
    INSERT INTO dataset_revision(dataset,ordinal,model,label,digest,origin,source_dataset,parent,patch,source_run)
    SELECT NEW.id,ordinal+1,NEW.model,NEW.name,NEW.plan_digest,'edit',NEW.id,id,NEW.patch,
        (SELECT value->>'from_run' FROM json_each(NEW.patch) WHERE key>=coalesce(json_array_length(OLD.patch),0) AND value->>'from_run' IS NOT NULL LIMIT 1)
    FROM dataset_head WHERE dataset=NEW.id;
END;
CREATE TABLE execution_input(
    run TEXT PRIMARY KEY REFERENCES wb_runs(id) ON DELETE CASCADE,
    revision TEXT REFERENCES dataset_revision(id), prepared TEXT REFERENCES artifacts(sha256)
);
CREATE INDEX input_runs ON execution_input(revision);
-- Historical workers hashed the prepared input but didn't always retain it.
INSERT INTO execution_input(run,prepared)
    SELECT r.id,a.sha256 FROM wb_runs r LEFT JOIN artifacts a ON a.sha256=json_extract(r.config,'$.input_digest');
CREATE TRIGGER pin_execution AFTER INSERT ON wb_runs BEGIN
    INSERT INTO execution_input(run,revision) VALUES(NEW.id,(SELECT id FROM dataset_head WHERE dataset=NEW.dataset));
END;
CREATE TABLE experiment_input(
    experiment TEXT NOT NULL REFERENCES wb_experiments(id) ON DELETE CASCADE,
    dataset TEXT NOT NULL, held INTEGER NOT NULL, position INTEGER NOT NULL,
    revision TEXT REFERENCES dataset_revision(id), PRIMARY KEY(experiment,dataset), UNIQUE(experiment,held,position)
);
CREATE INDEX input_experiments ON experiment_input(dataset);
CREATE VIEW selected_inputs AS
    SELECT e.id,j.value AS dataset,0 AS held,j.key AS position FROM wb_experiments e,json_each(e.datasets) j
    UNION ALL SELECT e.id,j.value,1,j.key FROM wb_experiments e,json_each(e.held_out_datasets) j;
INSERT INTO experiment_input(experiment,dataset,held,position) SELECT * FROM selected_inputs;
CREATE TRIGGER experiment_selection AFTER INSERT ON wb_experiments BEGIN
    INSERT INTO experiment_input SELECT s.*,h.id FROM selected_inputs s LEFT JOIN dataset_head h ON h.dataset=s.dataset WHERE s.id=NEW.id;
END;
CREATE TRIGGER final_selection AFTER UPDATE OF held_out_datasets ON wb_experiments BEGIN
    INSERT INTO experiment_input SELECT s.*,h.id FROM selected_inputs s LEFT JOIN dataset_head h ON h.dataset=s.dataset WHERE s.id=NEW.id AND s.held=1;
END;
