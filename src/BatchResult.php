<?php

namespace RustPdf;

use Countable;
use IteratorAggregate;
use RustPdf\Exceptions\RenderException;
use Traversable;

/**
 * The results of `Batch::run()`, in the order the documents were added.
 *
 * @implements IteratorAggregate<int, BatchItemResult>
 */
final class BatchResult implements Countable, IteratorAggregate
{
    /**
     * @param  list<BatchItemResult>  $items
     */
    public function __construct(public readonly array $items) {}

    /** @return list<BatchItemResult> */
    public function successful(): array
    {
        return array_values(array_filter($this->items, fn (BatchItemResult $i) => $i->ok));
    }

    /** @return list<BatchItemResult> */
    public function failed(): array
    {
        return array_values(array_filter($this->items, fn (BatchItemResult $i) => ! $i->ok));
    }

    public function allSucceeded(): bool
    {
        return $this->failed() === [];
    }

    public function get(string|int $id): ?BatchItemResult
    {
        foreach ($this->items as $item) {
            if ($item->id === $id) {
                return $item;
            }
        }

        return null;
    }

    /**
     * @throws RenderException when any document failed, naming each one
     */
    public function throwIfFailed(): static
    {
        $failed = $this->failed();
        if ($failed !== []) {
            $lines = array_map(fn (BatchItemResult $i) => "  [{$i->id}] {$i->errorCode()}: {$i->errorMessage()}", $failed);

            throw new RenderException(
                count($failed).' of '.count($this->items)." documents failed:\n".implode("\n", $lines),
                $failed[0]->errorCode(),
                null,
                array_merge(...array_map(fn (BatchItemResult $i) => $i->diagnostics, $failed)),
            );
        }

        return $this;
    }

    public function count(): int
    {
        return count($this->items);
    }

    public function getIterator(): Traversable
    {
        yield from $this->items;
    }
}
