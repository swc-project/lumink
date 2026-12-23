<?php
function greet(string $name, ?int $count = null): string {
    return $name;
}
greet(name: 'café😀', count: strlen('x'));
$copy = static fn(string $value): string => $value;
