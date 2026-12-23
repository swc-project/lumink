<?php
$name = 'café';
$simple = 'one\'two\\three';
$text = "Hello {$name}\n😀";
$document = <<<TEXT
Hello {$name}
TEXT;
$literal = <<<'TEXT'
Plain $name
TEXT;
