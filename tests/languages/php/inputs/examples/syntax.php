<?php
function greet(string $name): string {
    $message = "Hello {$name}";
    if (strlen($name) > 0) {
        return $message;
    }
    return '';
}
$values = [1, 2.5, true, false, null];
$number = (  int  ) '42';
echo greet(name: 'café😀'), $number;
