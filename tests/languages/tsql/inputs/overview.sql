DECLARE @max_seconds int = 30;

-- The recorder writes '?' when it loses timecode.
SELECT title, TRY_CONVERT(int, raw_duration) AS seconds
INTO #takes
FROM (VALUES
    (N'L''orage', '48'),
    (N'Écho', '?')
) AS track(title, raw_duration);

SELECT title, seconds - @max_seconds AS [Overrun (s)]
FROM #takes
WHERE seconds > @max_seconds;
IF @@ROWCOUNT = 0 PRINT N'No overruns';

DROP TABLE #takes;
GO
