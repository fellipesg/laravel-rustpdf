# Rendering many documents (batch)

Rendering 79 invoices as 79 `Pdf::...->save()` calls starts 79 processes. `Pdf::batch()` renders them from one `htmlpdf batch` process, in parallel, and each PDF is byte-identical to the one `save()` would write.

```php
use RustPdf\Facades\Pdf;

$result = Pdf::batch()
    ->setPaper('a4')                                   // options for every document
    ->collapseAdjacentBreaks()
    ->jobs(4)                                          // worker processes (default: CPU count)
    ->addView('invoices.show', ['invoice' => $a], storage_path('app/invoices/a.pdf'), id: 'a')
    ->addHtml($html, storage_path('app/invoices/b.pdf'), ['margin' => 10], id: 'b')   // options for this one
    ->addFile(resource_path('legacy/c.html'), storage_path('app/invoices/c.pdf'), id: 'c')
    ->run();

// or, from a list
$result = Pdf::batch(
    $invoices->map(fn ($i) => [
        'view' => 'invoices.show', 'data' => ['invoice' => $i],
        'output' => storage_path("app/invoices/{$i->id}.pdf"), 'id' => $i->id,
    ])->all()
)->run();

foreach ($result->failed() as $item) {
    Log::error("invoice {$item->id}: {$item->errorCode()} {$item->errorMessage()}");
}
$result->throwIfFailed();          // or throw a RenderException naming every failed document
```

- Documents are always written to files (`output` is required); the PDFs never enter PHP memory.
- `run()` returns a `BatchResult` (iterable, `count()`, `successful()`, `failed()`, `allSucceeded()`, `get($id)`) of `BatchItemResult`s in the order the documents were added, each with `ok`, `output`, `bytes`, `milliseconds`, `diagnostics` (that document's warnings, as `getWarnings()` gives for one document) and `errorCode()` / `errorMessage()`.
- **One failing document does not stop the others.** Only a failure of the process itself (binary missing, `timeout()` exceeded, bad arguments) throws `RenderException`.
- Without an `id` the position is used. Ids must be unique.
- Views and HTML are rendered by Blade in PHP, so the whole list is built in memory before the process starts; for tens of thousands of documents, run several batches of a few hundred.
- `timeout(seconds)` limits the whole batch (default: no limit; `rustpdf.timeout` is the per-document limit of single renders).

The protocol (JSON Lines in and out, exit codes, worker processes) is described in [`rust/README.md`](../rust/README.md#batch-mode).
