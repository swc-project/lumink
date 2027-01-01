-- Keep the two fastest climbs on each trail.
WITH climbs AS (
    SELECT 'Crête' AS trail, unnest([148, 125, 139]) AS elapsed
    UNION ALL
    SELECT 'Forêt', unnest([101, 89, 96])
)
FROM climbs
SELECT * EXCLUDE (elapsed),
       elapsed // 60 AS mins, elapsed % 60 AS secs
QUALIFY row_number() OVER (PARTITION BY trail ORDER BY elapsed) <= 2
ORDER BY ALL;
