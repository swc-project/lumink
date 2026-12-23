<?php
declare(strict_types=1);

namespace App\Orders;

use DateTimeImmutable;
use RuntimeException;

interface Inventory {
    public function available(string $sku): int;
    public function reserve(string $sku, int $quantity): void;
}

enum State: string {
    case Pending = 'pending';
    case Accepted = 'accepted';
    case Rejected = 'rejected';
}

final readonly class Line {
    public function __construct(
        public string $sku,
        public int $quantity,
        public float $unitPrice,
    ) {}

    public function total(): float {
        return $this->quantity * $this->unitPrice;
    }
}

final class Order {
    private const float TAX_RATE = 0.08;
    private State $state = State::Pending;
    private array $lines = [];

    public function __construct(
        private readonly string $id,
        private readonly DateTimeImmutable $createdAt,
    ) {}

    public function add(Line $line): void {
        if ($this->state !== State::Pending) {
            throw new RuntimeException('Order is already closed');
        }
        $this->lines[] = $line;
    }

    public function accept(Inventory $inventory): array {
        $total = 0.0;
        foreach ($this->lines as $line) {
            if ($inventory->available($line->sku) < $line->quantity) {
                $this->state = State::Rejected;
                return ['id' => $this->id, 'state' => $this->state->value];
            }
            $inventory->reserve($line->sku, $line->quantity);
            $total += $line->total();
        }
        $this->state = State::Accepted;
        return [
            'id' => $this->id,
            'state' => $this->state->value,
            'total' => round($total * (1 + self::TAX_RATE), 2),
            'createdAt' => $this->createdAt->format('c'),
        ];
    }
}

function receipt(array $result): string {
    $encode = static fn(mixed $value): string => htmlspecialchars((string) $value);
    $id = $encode($result['id']);
    $state = $encode($result['state']);
    return <<<HTML
<article data-id="{$id}">
    <h1>Order {$id}</h1>
    <p>Status: {$state}</p>
</article>
HTML;
}

$order = new Order('订单-42', new DateTimeImmutable('2026-11-07'));
$order->add(new Line(sku: 'café', quantity: 2, unitPrice: 12.50));
try {
    $result = $order->accept($inventory);
    echo receipt($result);
} catch (RuntimeException $error) {
    error_log($error->getMessage());
}
