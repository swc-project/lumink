#!/usr/bin/env php
<?php
namespace App\Catalog;

use DateTimeImmutable as Clock;
use function strlen as length;
use const PHP_VERSION as VERSION;
use Vendor\Package\{Thing, Other as Alias};

#[Entity(name: "catalog")]
abstract class Base {}
interface Named { public function name(): string; }
trait Described { public function describe(): string { return __METHOD__; } }
enum Status: string { case Ready = 'ready'; case Waiting = 'waiting'; }

final class Item extends Base implements Named {
    use Described { describe as description; }
    public const int LIMIT = 12;
    private static int $count = 0;
    public readonly string $code;

    public function __construct(private string $title, public Status $status = Status::Ready) {
        $this->code = "sku-{$title}";
        self::$count++;
    }

    public function name(): string { return $this->title; }
    public static function make(string $title): self { return new self($title); }
}

/** Example function. */
function render(Named $item, ?Clock $clock = null): string {
    $name = $item->name();
    $convert = static fn(string $text): string => strtoupper($text);
    $values = [1, 2.5, 0xff, true, false, null];
    $result = match ($item instanceof Item) {
        true => $convert($name),
        default => 'unknown',
    };
    if ($clock?->format('Y') !== null && length($name) > 0) {
        return $result . VERSION;
    }
    goto fallback;
    fallback: return $name;
}

$item = Item::make(title: 'café');
echo render($item), Item::LIMIT, __FILE__;
?>
<section class="catalog"><?= $item->name() ?></section>
