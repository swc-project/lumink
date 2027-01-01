CREATE TABLE pours (
    `tap-id` VARCHAR(24) PRIMARY KEY,
    ml BIGINT UNSIGNED NOT NULL
) ENGINE=InnoDB;

# Increment the counter atomically across kiosks.
DELIMITER //
CREATE PROCEDURE refill(IN tap VARCHAR(24), IN amount INT UNSIGNED)
BEGIN
    INSERT INTO pours (`tap-id`, ml) VALUES (tap, amount)
    ON DUPLICATE KEY UPDATE ml = ml + amount;
END//
DELIMITER ;

SET @tap = 'Café d\'Or';
CALL refill(@tap, 250);
