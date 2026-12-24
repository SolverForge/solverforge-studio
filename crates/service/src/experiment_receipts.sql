-- A creation receipt can identify a deleted input and its assigned runs.
-- Preserve what it said, without inferring a revision from today's head.
CREATE TABLE experiment_receipt(
    experiment TEXT NOT NULL, dataset TEXT NOT NULL, version_index INTEGER NOT NULL,
    repetition INTEGER NOT NULL, expected_run TEXT NOT NULL, label TEXT,
    PRIMARY KEY(experiment,dataset,version_index,repetition),
    FOREIGN KEY(experiment,dataset) REFERENCES experiment_input(experiment,dataset) ON DELETE CASCADE
);
WITH reports AS (
    SELECT response->'$.experiment' AS doc FROM receipts WHERE json_type(response,'$.experiment.id')='text'
), cells AS (
    SELECT doc,c.value AS cell,0 AS held FROM reports,json_each(doc,'$.cells') c
    UNION ALL SELECT doc,c.value,1 FROM reports,json_each(doc,'$.final.cells') c
), pairs AS (
    SELECT s.experiment,s.dataset,c.cell->>'column' AS col,j.value->>'repeat' AS rep,
           j.value->>'run_id' AS run,n.value AS label
      FROM cells c JOIN experiment_input s ON s.experiment=c.doc->>'id'
        AND s.dataset=c.cell->>'dataset_id' AND s.held=c.held
      JOIN wb_experiments e ON e.id=s.experiment
      JOIN json_each(e.versions) v ON v.key=c.cell->>'column'
      JOIN json_each(c.cell,'$.samples') j
      LEFT JOIN json_each(c.doc,'$.dataset_names') n ON n.key=s.dataset AND n.type='text'
     WHERE json_type(j.value,'$.repeat')='integer' AND json_type(j.value,'$.run_id')='text'
       AND j.value->>'repeat' BETWEEN 1 AND CASE WHEN s.held THEN 1 ELSE e.repeats END
       AND NOT EXISTS (SELECT 1 FROM experiment_cell m WHERE m.experiment=s.experiment)
)
INSERT INTO experiment_receipt
    SELECT experiment,dataset,col,rep,min(run),CASE WHEN count(DISTINCT label)=1 THEN min(label) END
    FROM pairs GROUP BY experiment,dataset,col,rep HAVING count(DISTINCT run)=1;
