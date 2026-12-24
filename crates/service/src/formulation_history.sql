-- Keep the latest-result cache for reopening a file. History is append-only:
-- two invocations can produce the same report bytes.
CREATE TABLE formulation_execution(
    id TEXT PRIMARY KEY DEFAULT ('execution-' || lower(hex(randomblob(16)))),
    revision TEXT NOT NULL REFERENCES revisions(id), file TEXT NOT NULL,
    artifact TEXT NOT NULL REFERENCES artifacts(sha256), mode TEXT, status TEXT,
    objective TEXT, source TEXT, mapping TEXT, created TEXT NOT NULL
);
CREATE INDEX executions_by_source ON formulation_execution(revision,file);
CREATE INDEX executions_by_report ON formulation_execution(artifact);
INSERT INTO formulation_execution(revision,file,artifact,mode,status,objective,source,mapping,created)
SELECT r.id,c.response->>'file',a.sha256,c.response->>'$.report.mode',c.response->>'$.report.status',
       c.response->>'$.report.objective',c.response->>'digest',c.response->>'mapping_digest',c.created_at
FROM receipts c JOIN revisions r ON r.id=c.response->>'revision' AND r.project_id=c.project_id
JOIN artifacts a ON a.sha256=c.response->>'artifact'
WHERE c.response->>'$.report.mode' <> 'inspect' AND json_type(c.response,'$.file')='text'
ORDER BY c.rowid;
-- Large replies may only have a report reference. Keep the known relation,
-- not a guess about the mode or outcome. Detail verifies the stored report.
INSERT INTO formulation_execution(revision,file,artifact,created)
SELECT f.revision,f.file,f.artifact,a.created_at FROM formulation_results f
JOIN artifacts a ON a.sha256=f.artifact
WHERE NOT EXISTS(SELECT 1 FROM formulation_execution e WHERE e.artifact=f.artifact AND e.revision=f.revision AND e.file=f.file);
