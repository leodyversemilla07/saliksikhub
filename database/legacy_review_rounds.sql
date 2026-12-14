UPDATE manuscripts SET status = 'revision_submitted'
WHERE status = 'submitted' AND EXISTS (
    SELECT 1 FROM manuscript_revisions v
    WHERE v.manuscript_id = manuscripts.id AND v.previous_status IN ('minor_revision_required', 'major_revision_required')
);

-- The original file is recoverable only when no revision changed the manuscript.
WITH legacy_rounds AS (
    SELECT manuscript_id, review_round, MIN(invitation_sent_at) AS invited_at
    FROM reviews
    GROUP BY manuscript_id, review_round
), round_files AS (
    SELECT r.manuscript_id, r.review_round, r.invited_at, m.status,
           CASE WHEN m.revised_at IS NULL AND NOT EXISTS (
               SELECT 1 FROM manuscript_revisions v WHERE v.manuscript_id = m.id
           ) THEN NULLIF(m.manuscript_path, '') END AS manuscript_path,
           MAX(r.review_round) OVER (PARTITION BY r.manuscript_id) AS last_round
    FROM legacy_rounds r JOIN manuscripts m ON m.id = r.manuscript_id
)
INSERT INTO review_rounds (manuscript_id, number, manuscript_path, created_at, closed_at)
SELECT manuscript_id, review_round, manuscript_path, invited_at,
       CASE WHEN manuscript_path IS NULL OR review_round <> last_round OR
           status NOT IN ('under_review', 'awaiting_reviewer_selection', 'awaiting_reviewer_assignment', 'in_review')
       THEN CURRENT_TIMESTAMP END
FROM round_files;

UPDATE reviews SET status = 'cancelled'
WHERE status IN ('invited', 'accepted', 'in_progress') AND EXISTS (
    SELECT 1 FROM review_rounds r
    WHERE r.manuscript_id = reviews.manuscript_id AND r.number = reviews.review_round AND r.closed_at IS NOT NULL
);
