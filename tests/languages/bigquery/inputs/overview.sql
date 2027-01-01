# Keep failed readings in the count for each probe.
WITH readings AS (
  SELECT
    SPLIT(line, '=')[SAFE_OFFSET(0)] AS probe,
    SAFE_CAST(REGEXP_EXTRACT(line, r'=(-?\d+\.\d+)$') AS FLOAT64) AS celsius
  FROM UNNEST(SPLIT("""東=2.5
西=offline
東=-0.5""", '\n')) AS line
)
SELECT probe, COUNTIF(celsius IS NULL) AS missed, AVG(celsius) AS mean_c
FROM readings
GROUP BY probe;
