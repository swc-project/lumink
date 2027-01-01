CREATE FUNCTION shipping_label(jsonb) RETURNS text
LANGUAGE sql IMMUTABLE STRICT AS $label$
    SELECT ($1 ->> 'recipient') || E'\n' ||
           ($1 #>> '{address,city}');
$label$;

SELECT shipping_label($parcel${
    "recipient": "Atelier d'été",
    "address": {"city": "Liège"}
}$parcel$::jsonb);
