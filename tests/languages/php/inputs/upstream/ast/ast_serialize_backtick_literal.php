<?php

try {
    assert(false && `echo -n ""`);
} catch (Throwable $e) {
    echo $e::class, ': ', $e->getMessage(), "\n";
}

?>
