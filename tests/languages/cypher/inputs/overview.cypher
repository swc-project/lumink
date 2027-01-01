// Find the fewest step-free connections to each exit.
MATCH route = (p:Platform {code: $platform})
              -[:LIFT|RAMP*1..5]->(e:`Street Exit`)
WHERE all(n IN nodes(route) WHERE NOT coalesce(n.closed, false))
WITH e, min(length(route)) AS hops
OPTIONAL MATCH (e)-[front:FACES]->(s:Street)
WHERE front.accessible = true
RETURN e.code AS gate,
       coalesce(s.name, 'Rue non précisée') AS street,
       hops
ORDER BY hops, gate
LIMIT 5;
