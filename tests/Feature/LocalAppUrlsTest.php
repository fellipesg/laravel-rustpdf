<?php

namespace RustPdf\Tests\Feature;

use RustPdf\Facades\Pdf;
use RustPdf\Options;
use RustPdf\Tests\TestCase;

class LocalAppUrlsTest extends TestCase
{
    private string $public;

    private string $secret;

    protected function setUp(): void
    {
        parent::setUp();

        $this->public = sys_get_temp_dir().'/rustpdf-public-'.bin2hex(random_bytes(4));
        $this->secret = $this->public.'-secret.txt';
        mkdir($this->public.'/img', 0777, true);
        file_put_contents($this->public.'/img/logo.png', 'png');
        file_put_contents($this->public.'/img/my logo.png', 'png');
        file_put_contents($this->public.'/site.css', 'p{}');
        file_put_contents($this->secret, 'secret');

        config([
            'app.url' => 'https://app.test',
            'rustpdf.public_path' => $this->public,
        ]);
    }

    protected function tearDown(): void
    {
        @unlink($this->secret);
        @unlink($this->public.'/link.png');
        @unlink($this->public.'/img/logo.png');
        @unlink($this->public.'/img/my logo.png');
        @unlink($this->public.'/site.css');
        @rmdir($this->public.'/img');
        @rmdir($this->public);

        parent::tearDown();
    }

    /**
     * @param  array<string, mixed>  $options
     */
    private function sentHtml(string $html, array $options = []): string
    {
        Pdf::loadHTML($html)->setOptions($options)->output();

        return $this->lastCall()['html'];
    }

    private function real(string $relative): string
    {
        return implode('/', array_map('rawurlencode', explode('/', realpath($this->public.'/'.$relative))));
    }

    public function test_img_link_and_css_urls_of_the_app_become_local_files(): void
    {
        $html = $this->sentHtml(<<<'HTML'
            <link rel="stylesheet" href="https://app.test/site.css?v=3">
            <style>.a { background: url("https://app.test/img/logo.png") } .b { background: url(https://app.test/img/logo.png) }</style>
            <p style="background:url('https://app.test/img/logo.png')">x</p>
            <img src="https://app.test/img/logo.png"> <img class="x" src='https://app.test/img/my%20logo.png'>
            HTML);

        $logo = $this->real('img/logo.png');
        $this->assertStringContainsString('href="'.$this->real('site.css').'"', $html);
        $this->assertStringContainsString('url("'.$logo.'")', $html);
        $this->assertStringContainsString('url('.$logo.')', $html);
        $this->assertStringContainsString("url('".$logo."')", $html);
        $this->assertStringContainsString('src="'.$logo.'"', $html);
        $this->assertStringContainsString("src='".$this->real('img/my logo.png')."'", $html);
        $this->assertStringNotContainsString('app.test', $html);
    }

    public function test_it_works_with_remote_fetching_off_and_does_not_touch_links_or_text(): void
    {
        $html = $this->sentHtml('<a href="https://app.test/img/logo.png">https://app.test/img/logo.png</a><img src="https://app.test/img/logo.png">');

        $this->assertStringContainsString('<a href="https://app.test/img/logo.png">https://app.test/img/logo.png</a>', $html);
        $this->assertStringContainsString('src="'.$this->real('img/logo.png').'"', $html);
        $this->assertFalse($this->lastCall()['options']['remote_enabled']);
    }

    public function test_the_root_of_asset_and_url_and_a_path_prefix_are_recognised(): void
    {
        config(['app.url' => 'https://other.test']);
        $this->app['url']->forceRootUrl('https://cdn.test/sub');

        $html = $this->sentHtml('<img src="'.asset('img/logo.png').'"><img src="'.url('/img/logo.png').'">');

        $this->assertSame(2, substr_count($html, $this->real('img/logo.png')));
    }

    public function test_urls_that_are_missing_outside_public_or_foreign_are_left_alone(): void
    {
        $name = basename($this->secret);
        $in = [
            'https://app.test/img/missing.png',
            'https://app.test/../'.$name,
            'https://app.test/img/../../'.$name,
            'https://app.test/img/%2e%2e/%2e%2e/'.$name,
            'https://app.test/img',
            'https://app.test:8443/img/logo.png',
            'http://app.test/img/logo.png',
            'https://evil.test/img/logo.png',
            'https://app.test.evil.test/img/logo.png',
            'https://user@app.test/img/logo.png',
        ];
        $html = $this->sentHtml(implode('', array_map(fn ($u) => '<img src="'.$u.'">', $in)));

        foreach ($in as $url) {
            $this->assertStringContainsString('src="'.$url.'"', $html);
        }
    }

    public function test_a_symlink_that_leaves_public_is_not_followed(): void
    {
        symlink($this->secret, $this->public.'/link.png');

        $html = $this->sentHtml('<img src="https://app.test/link.png">');

        $this->assertStringContainsString('src="https://app.test/link.png"', $html);
    }

    public function test_it_can_be_switched_off_and_the_key_never_reaches_the_binary(): void
    {
        $html = $this->sentHtml('<img src="https://app.test/img/logo.png">', ['local_app_urls' => false]);

        $this->assertStringContainsString('src="https://app.test/img/logo.png"', $html);
        $this->assertArrayNotHasKey('local_app_urls', $this->lastCall()['options']);

        config(['rustpdf.options.local_app_urls' => false]);
        $this->assertStringContainsString('https://app.test/img/logo.png', $this->sentHtml('<img src="https://app.test/img/logo.png">'));

        config(['rustpdf.options.local_app_urls' => true]);
        $this->sentHtml('<p>x</p>');
        $this->assertArrayNotHasKey('local_app_urls', $this->lastCall()['options']);
    }

    public function test_remote_options_are_mapped_and_dompdf_names_are_accepted(): void
    {
        Pdf::loadHTML('<p>x</p>')
            ->setOptions(['isRemoteEnabled' => true, 'allowedRemoteHosts' => 'a.com, *.b.com', 'remote_timeout' => 5])
            ->output();

        $options = $this->lastCall()['options'];
        $this->assertTrue($options['remote_enabled']);
        $this->assertSame(['a.com', '*.b.com'], $options['allowed_remote_hosts']);
        $this->assertSame(5, $options['remote_timeout']);

        $this->assertSame(['x.com'], Options::normalize(['allowed_remote_hosts' => ['x.com']])['allowed_remote_hosts']);
        $this->assertArrayNotHasKey('allowed_remote_hosts', Options::compact(Options::normalize(['allowed_remote_hosts' => []])));
    }

    public function test_batch_jobs_get_the_rewritten_html_too(): void
    {
        $job = Pdf::loadHTML('<img src="https://app.test/img/logo.png">')->toJob();

        $this->assertStringContainsString('src="'.$this->real('img/logo.png').'"', $job['html']);
    }
}
