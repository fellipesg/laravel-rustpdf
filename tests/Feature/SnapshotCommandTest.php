<?php

namespace RustPdf\Tests\Feature;

use Illuminate\Filesystem\Filesystem;
use RustPdf\Console\SnapshotCommand;
use RustPdf\Tests\TestCase;

/**
 * Argument handling of rustpdf:snapshot, against the fake binary: no PDF is read here. The comparison itself is
 * tested in tests/Integration/SnapshotCommandTest.php.
 */
class SnapshotCommandTest extends TestCase
{
    private string $dir;

    protected function setUp(): void
    {
        parent::setUp();
        $this->dir = sys_get_temp_dir().'/rustpdf-snapcmd-'.bin2hex(random_bytes(4));
        mkdir($this->dir);
        config(['rustpdf.snapshots.path' => $this->dir.'/snapshots', 'rustpdf.snapshots.documents' => []]);
    }

    protected function tearDown(): void
    {
        (new Filesystem)->deleteDirectory($this->dir);
        parent::tearDown();
    }

    public function test_a_view_and_all_together_is_an_error(): void
    {
        $this->artisan('rustpdf:snapshot', ['view' => 'invoice', '--all' => true])
            ->expectsOutputToContain('either a view or --all')
            ->assertExitCode(2);
    }

    public function test_neither_a_view_nor_all_is_an_error(): void
    {
        $this->artisan('rustpdf:snapshot')
            ->expectsOutputToContain('Give a view name, or --all')
            ->assertExitCode(2);
    }

    public function test_a_bad_from_value_is_an_error(): void
    {
        $this->artisan('rustpdf:snapshot', ['view' => 'invoice', '--from' => 'chrome'])
            ->expectsOutputToContain('--from must be rustpdf or dompdf')
            ->assertExitCode(2);
    }

    public function test_check_and_update_together_is_an_error(): void
    {
        $this->artisan('rustpdf:snapshot', ['view' => 'invoice', '--check' => true, '--update' => true])
            ->expectsOutputToContain('use one of them')
            ->assertExitCode(2);
    }

    public function test_strict_needs_check(): void
    {
        $this->artisan('rustpdf:snapshot', ['view' => 'invoice', '--strict' => true])
            ->expectsOutputToContain('--strict only applies with --check')
            ->assertExitCode(2);
    }

    public function test_data_and_name_are_refused_with_all(): void
    {
        $this->artisan('rustpdf:snapshot', ['--all' => true, '--name' => 'x'])
            ->expectsOutputToContain('with --all, set them per document')
            ->assertExitCode(2);
    }

    public function test_an_unknown_view_is_an_error(): void
    {
        $this->artisan('rustpdf:snapshot', ['view' => 'no.such.view'])
            ->expectsOutputToContain('is not a Blade view')
            ->assertExitCode(2);
    }

    public function test_a_missing_data_file_is_an_error(): void
    {
        $this->artisan('rustpdf:snapshot', ['view' => 'invoice', '--data' => $this->dir.'/none.json'])
            ->expectsOutputToContain('does not exist')
            ->assertExitCode(2);
    }

    public function test_a_data_file_with_another_extension_is_an_error(): void
    {
        file_put_contents($file = $this->dir.'/data.txt', '{}');

        $this->artisan('rustpdf:snapshot', ['view' => 'invoice', '--data' => $file])
            ->expectsOutputToContain('must be a .json or a .php file')
            ->assertExitCode(2);
    }

    public function test_a_php_data_file_must_return_an_array(): void
    {
        file_put_contents($file = $this->dir.'/data.php', '<?php return "text";');

        $this->artisan('rustpdf:snapshot', ['view' => 'invoice', '--data' => $file])
            ->expectsOutputToContain('must return an array')
            ->assertExitCode(2);
    }

    public function test_a_json_data_file_must_hold_an_object(): void
    {
        file_put_contents($file = $this->dir.'/data.json', '"text"');

        $this->artisan('rustpdf:snapshot', ['view' => 'invoice', '--data' => $file])
            ->expectsOutputToContain('must hold a JSON object or list')
            ->assertExitCode(2);
    }

    public function test_from_dompdf_says_so_when_laravel_dompdf_is_missing(): void
    {
        $this->app->bind(SnapshotCommand::class, fn () => new class extends SnapshotCommand
        {
            protected function dompdfInstalled(): bool
            {
                return false;
            }
        });

        $this->artisan('rustpdf:snapshot', ['view' => 'invoice', '--from' => 'dompdf'])
            ->expectsOutputToContain('composer require --dev barryvdh/laravel-dompdf')
            ->assertExitCode(2);

        $this->assertDirectoryDoesNotExist($this->dir.'/snapshots');
    }

    public function test_all_with_no_documents_is_a_warning_and_succeeds(): void
    {
        $this->artisan('rustpdf:snapshot', ['--all' => true])
            ->expectsOutputToContain('No documents')
            ->assertSuccessful();
    }

    public function test_all_reports_a_bad_entry_and_fails(): void
    {
        config(['rustpdf.snapshots.documents' => [['data' => null]]]);

        $this->artisan('rustpdf:snapshot', ['--all' => true])
            ->expectsOutputToContain("needs a 'view'")
            ->assertExitCode(2);
    }

    public function test_all_names_the_documents_that_failed(): void
    {
        config(['rustpdf.snapshots.documents' => [['view' => 'no.such.view', 'name' => 'gone']]]);

        $this->artisan('rustpdf:snapshot', ['--all' => true])
            ->expectsOutputToContain('FAILED gone')
            ->expectsOutputToContain('1 document(s): 1 FAILED')
            ->assertFailed();
    }
}
