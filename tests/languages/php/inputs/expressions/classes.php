<?php
namespace App;
use DateTimeImmutable as Clock;
interface Named { public function name(): string; }
final class Item implements Named {
    private string $title = 'café';
    public function name(): string { return $this->title; }
    public static function make(string $title): self { return new self(); }
}
$item = Item::make('😀');
$item->name();
