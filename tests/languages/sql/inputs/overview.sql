CREATE TABLE screenings (
    film VARCHAR(80) PRIMARY KEY,
    seats INTEGER NOT NULL CHECK (seats > 0)
);
CREATE TABLE sales (
    film VARCHAR(80) REFERENCES screenings (film),
    tickets INTEGER NOT NULL
);

INSERT INTO screenings VALUES ('L''heure bleue', 90), ('夜航', 80);
INSERT INTO sales VALUES ('夜航', 52), ('夜航', 28);

-- Find unassigned sales before closing the register.
SELECT * FROM sales WHERE film IS NULL AND tickets > 0;

-- Keep screenings on the board even before the first sale.
WITH sold AS (
    SELECT film, SUM(tickets) AS booked
    FROM sales GROUP BY film HAVING SUM(tickets) > 0
)
SELECT s.film, s.seats - COALESCE(t.booked, 0) AS "Seats left"
FROM screenings s
LEFT JOIN sold t ON t.film = s.film
ORDER BY CASE WHEN t.booked >= s.seats THEN 1 ELSE 0 END, "Seats left" DESC;
