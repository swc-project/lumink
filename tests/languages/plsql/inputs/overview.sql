DECLARE
  PROCEDURE print_postage(p_grams IN PLS_INTEGER) IS
    fee NUMBER(6, 2) := 2.40;
  BEGIN
    IF p_grams > 500 THEN
      fee := fee + 1.15;
    END IF;
    dbms_output.put_line(q'[Frais d'envoi : ]' || fee || ' €');
  END print_postage;
BEGIN
  print_postage(p_grams => 720);
END;
/
