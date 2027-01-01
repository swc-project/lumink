SET target_c = 1200;

-- Each kiln report contains one entry per glaze.
WITH kiln AS (
  SELECT PARSE_JSON($$[
    {"glaze": "青磁", "peak": 1235},
    {"glaze": "Ash", "peak": 1180}
  ]$$) AS readings
)
SELECT
  cone.value:glaze::STRING AS "Glaze",
  cone.value:peak::NUMBER AS peak_c,
  IFF(peak_c >= $target_c, 'ready', 'refire') AS verdict
FROM kiln, LATERAL FLATTEN(INPUT => readings) AS cone
ORDER BY peak_c DESC;
