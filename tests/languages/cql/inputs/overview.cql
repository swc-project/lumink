// Retain the last twelve hours of tide readings.
CREATE TABLE tide_log (
    pier text,
    reading timeuuid,
    level_cm int,
    flags set<text>,
    PRIMARY KEY (pier, reading)
) WITH CLUSTERING ORDER BY (reading DESC);

INSERT INTO tide_log (pier, reading, level_cm, flags)
VALUES ('São João', now(), 128, {'ebb', 'verified'})
USING TTL 43200;

SELECT toTimestamp(reading), level_cm, TTL(level_cm) AS seconds_left
FROM tide_log
WHERE pier = 'São João'
LIMIT 6;
