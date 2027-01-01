-- Store each shade as three bytes, in RGB order.
CREATE TABLE swatches (
    shade TEXT PRIMARY KEY,
    rgb BLOB NOT NULL CHECK (length(rgb) = 3)
) WITHOUT ROWID;

INSERT OR REPLACE INTO swatches (shade, rgb)
VALUES ('藍色', X'264348'), ('Azur', X'007FFF');

SELECT shade, '#' || hex(rgb) AS [CSS color]
FROM swatches
WHERE shade GLOB :pattern
ORDER BY shade COLLATE NOCASE LIMIT ?2;
