-- Keep identities and states in the confirmation fingerprint even when two
-- affected records have the same display name. Archive removes only links.
SELECT json_array('run',id,status,plan_digest,judged_score,judge_error,label) AS item FROM wb_runs
 WHERE (?1='experiment' AND experiment=?2) OR (?1='dataset' AND dataset=?2)
    OR (?1='model' AND model=?2) OR (?1='profile' AND profile=?2)
UNION ALL SELECT json_array('dataset',d.id,h.id,d.name,d.tags,d.held_out,(SELECT json_group_array(binding ORDER BY binding) FROM revision_check WHERE revision=h.id))
 FROM wb_datasets d JOIN dataset_head h ON h.dataset=d.id
 WHERE (?1='model' AND d.model=?2) OR (?1='dataset' AND (d.id=?2 OR d.parent=?2))
UNION ALL SELECT json_array('profile',id,revision,is_default,name) FROM wb_profiles
 WHERE (?1='model' AND model=?2) OR (?1='profile' AND id=?2)
UNION ALL SELECT json_array('build',id,build_digest,status) FROM wb_builds WHERE ?1='model' AND model=?2
UNION ALL SELECT json_array('model',id,version,engine) FROM wb_models WHERE ?1='model' AND id=?2
UNION ALL SELECT json_array('experiment',id,name,version_digest,final_run_at) FROM wb_experiments WHERE ?1='experiment' AND id=?2
UNION ALL SELECT json_array('selection',experiment,dataset,revision,held) FROM experiment_input
 WHERE (?1='experiment' AND experiment=?2) OR (?1='dataset' AND dataset=?2)
UNION ALL SELECT json_array('problem',problem,max(revision)) FROM problem_revisions WHERE ?1='problem' AND problem=?2 GROUP BY problem
UNION ALL SELECT json_array('model link',target) FROM problem_model WHERE ?1='problem' AND problem=?2
UNION ALL SELECT json_array('dataset link',target) FROM problem_dataset WHERE ?1='problem' AND problem=?2
UNION ALL SELECT json_array('session link',target) FROM problem_session WHERE ?1='problem' AND problem=?2
UNION ALL SELECT json_array('build link',build) FROM problem_builds WHERE ?1='problem' AND problem=?2
UNION ALL SELECT json_array('preference',model,profile,revision) FROM problem_profile WHERE ?1='problem' AND problem=?2
ORDER BY 1
