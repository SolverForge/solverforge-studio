-- One edge per role. Filter at the requested end without reading plan blobs.
WITH edges(dataset, revision, kind, target, role, label, owner, available) AS (
    SELECT v.dataset,v.id,'artifact',v.digest,'Source',v.label,NULL,a.sha256 IS NOT NULL
      FROM dataset_revision v LEFT JOIN artifacts a ON a.sha256=v.digest
    UNION ALL SELECT v.dataset,v.id,'artifact',m.plan,'Measured travel',v.label,NULL,a.sha256 IS NOT NULL
      FROM measured_input m JOIN dataset_revision v ON v.id=m.revision LEFT JOIN artifacts a ON a.sha256=m.plan
    UNION ALL SELECT v.dataset,v.id,'artifact',i.original,CASE WHEN i.filename IS NULL THEN 'Inline JSON' ELSE 'Imported file' END,coalesce(i.filename,v.label),q.problem,a.sha256 IS NOT NULL
      FROM revision_import i JOIN dataset_revision v ON v.id=i.revision LEFT JOIN artifacts a ON a.sha256=i.original LEFT JOIN revision_request q ON q.revision=i.revision
    UNION ALL SELECT v.dataset,v.id,'artifact',p.digest,'Parent revision',p.label,NULL,a.sha256 IS NOT NULL
      FROM dataset_revision v JOIN dataset_revision p ON p.id=v.parent LEFT JOIN artifacts a ON a.sha256=p.digest
    UNION ALL SELECT v.dataset,v.id,'artifact',c.binding->>'artifact','Check',c.binding->>'file',NULL,a.sha256 IS NOT NULL
      FROM revision_check c JOIN dataset_revision v ON v.id=c.revision LEFT JOIN artifacts a ON a.sha256=c.binding->>'artifact'
    UNION ALL SELECT v.dataset,v.id,'artifact',c.binding->>'source','Formulation',c.binding->>'file',NULL,a.sha256 IS NOT NULL
      FROM revision_check c JOIN dataset_revision v ON v.id=c.revision LEFT JOIN artifacts a ON a.sha256=c.binding->>'source'
    UNION ALL SELECT v.dataset,v.id,'run',v.source_run,'Derived from',coalesce(nullif(r.label,''),v.source_run),o.problem,r.id IS NOT NULL
      FROM dataset_revision v LEFT JOIN wb_runs r ON r.id=v.source_run LEFT JOIN run_owner o ON o.run=r.id WHERE v.source_run IS NOT NULL
    UNION ALL SELECT r.dataset,i.revision,'run',r.id,r.kind,coalesce(nullif(r.label,''),r.id),o.problem,1
      FROM wb_runs r LEFT JOIN execution_input i ON i.run=r.id LEFT JOIN run_owner o ON o.run=r.id
    UNION ALL SELECT r.dataset,i.revision,'profile',r.profile,'Run settings',coalesce(p.name,r.profile),o.problem,p.id IS NOT NULL
      FROM wb_runs r JOIN execution_input i ON i.run=r.id LEFT JOIN wb_profiles p ON p.id=r.profile LEFT JOIN run_owner o ON o.run=r.id WHERE r.profile IS NOT NULL
    UNION ALL SELECT i.dataset,i.revision,'experiment',e.id,CASE WHEN i.held THEN 'Held out' ELSE 'Working' END,e.name,o.problem,1
      FROM experiment_input i JOIN wb_experiments e ON e.id=i.experiment LEFT JOIN experiment_owner o ON o.experiment=e.id
    UNION ALL SELECT l.target,NULL,'problem',l.problem,'Linked',p.name,l.problem,NOT b.archived
      FROM problem_dataset l JOIN problems b ON b.id=l.problem JOIN problem_revisions p ON p.problem=b.id
      WHERE p.revision=(SELECT max(revision) FROM problem_revisions WHERE problem=b.id)
    UNION ALL SELECT v.dataset,v.id,'model',v.model,'Input for',coalesce((SELECT name FROM wb_models WHERE id=v.model),v.model),NULL,1 FROM dataset_head v
)
SELECT DISTINCT CASE WHEN ?1='dataset' THEN e.kind ELSE 'dataset' END AS kind,
       CASE WHEN ?1='dataset' THEN e.target ELSE e.dataset END AS target,
       e.revision,v.ordinal,e.role,CASE WHEN ?1='dataset' THEN e.label ELSE coalesce(d.name,v.label,e.dataset) END AS name,
       e.owner,CASE WHEN ?1='dataset' THEN e.available ELSE d.id IS NOT NULL END AS available,
       r.created_at,r.status,r.model,(SELECT name FROM problem_revisions WHERE problem=e.owner ORDER BY revision DESC LIMIT 1),
       r.score,r.feasible,(SELECT name FROM wb_profiles WHERE id=r.profile),r.config->>'profile_revision'
FROM edges e LEFT JOIN dataset_revision v ON v.id=e.revision LEFT JOIN wb_datasets d ON d.id=e.dataset
LEFT JOIN wb_runs r ON e.kind='run' AND r.id=e.target
WHERE ((?1='dataset' AND e.dataset=?2) OR (e.kind=?1 AND e.target=?2)) AND (?3 IS NULL OR e.revision=?3)
ORDER BY 4 DESC,9 DESC,5,1,2,3,7,6,8 LIMIT 13 OFFSET ?4
