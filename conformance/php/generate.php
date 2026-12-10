<?php

// Runs every case in ../cases through appstract/laravel-blade-directives and writes
// ../fixtures/<group>.json.
//
// Each case names a PHP template and its data. Laravel boots once with the package's service
// provider registered; every case renders its template, and the fixture records the exact output
// or the class of the exception. A case with a `route` renders through a route of the HTTP kernel,
// so `Route::currentRouteName()` is set. A case with `"debug": true` runs in a child process,
// because `@dd` ends the script: the fixture records the child's output and exit code.

declare(strict_types=1);

require __DIR__ . '/vendor/autoload.php';

use Appstract\BladeDirectives\BladeDirectivesServiceProvider;
use Illuminate\Contracts\Console\Kernel as ConsoleKernel;
use Illuminate\Contracts\Http\Kernel as HttpKernel;
use Illuminate\Foundation\Application;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Blade;
use Illuminate\Support\Facades\Route;
use Illuminate\Support\MessageBag;
use Illuminate\Support\ViewErrorBag;
use Illuminate\View\ViewException;

const PUBLIC_DIR = __DIR__ . '/public';
const DEFAULT_MANIFEST = '{"\/js\/app.js": "\/js\/app.js?id=abc123", "\/css\/app.css": "\/css\/app.css?id=def456"}';

if (($argv[1] ?? null) === '--debug-case') {
    $case = json_decode($argv[2], true, flags: JSON_THROW_ON_ERROR);
    [$app] = boot();
    apply_public($case['public'] ?? []);
    ob_start();
    echo 'OUTER ';
    echo render($app, null, $case)['html'] ?? '';
    ob_end_flush();
    exit(0);
}

$casesDir = dirname(__DIR__) . '/cases';
$outDir = dirname(__DIR__) . '/fixtures';
@mkdir($outDir, 0o755, true);
[$app, $http] = boot();
// Laravel's console handler needs services this minimal application doesn't bind; report ours.
set_exception_handler(static function (Throwable $error): never {
    fwrite(STDERR, get_class($error) . ': ' . $error->getMessage() . "\n" . $error->getTraceAsString() . "\n");
    exit(1);
});

$installed = json_decode((string) file_get_contents(__DIR__ . '/vendor/composer/installed.json'), true);
$versions = [];
foreach ($installed['packages'] ?? $installed as $package) {
    $versions[$package['name']] = $package['version'];
}
ksort($versions);

foreach (glob($casesDir . '/*.json') ?: [] as $file) {
    $group = basename($file, '.json');
    $cases = json_decode((string) file_get_contents($file), true, flags: JSON_THROW_ON_ERROR);
    $out = [];
    foreach ($cases['cases'] as $case) {
        if ($case['debug'] ?? false) {
            $out[] = ['id' => $case['id']] + debug($case);
            continue;
        }
        apply_public($case['public'] ?? []);
        $out[] = ['id' => $case['id']] + render($app, $http, $case);
        restore_public();
    }
    file_put_contents("$outDir/$group.json", encode([
        'generated_by' => [
            'generator' => 'conformance/php/generate.php',
            'php' => PHP_VERSION,
            'packages' => $versions,
        ],
        'group' => $group,
        'cases' => $out,
    ]));
}

/** Boots Laravel with the package registered. @return array{Application, HttpKernel} */
function boot(): array
{
    date_default_timezone_set('UTC');
    setlocale(LC_ALL, 'C');
    $compiled = sys_get_temp_dir() . '/oxblade-directives-' . bin2hex(random_bytes(6));
    mkdir($compiled, 0700) && mkdir("$compiled/cache", 0700);
    register_shutdown_function(static function () use ($compiled): void {
        foreach (array_merge(glob("$compiled/cache/*") ?: [], glob("$compiled/*.php") ?: []) as $file) {
            @unlink($file);
        }
        @rmdir("$compiled/cache");
        @rmdir($compiled);
    });

    $app = Application::configure(basePath: $compiled)->withExceptions()->create();
    $app->useBootstrapPath($compiled);
    $app->make(ConsoleKernel::class)->bootstrap();
    $app->usePublicPath(PUBLIC_DIR);
    config([
        'app.debug' => false,
        'app.url' => 'https://example.test',
        'app.mix_url' => '',
        'app.mix_hot_proxy_url' => '',
        'view.compiled' => $compiled,
        'session.driver' => 'array',
        'logging.default' => 'null',
    ]);
    $app->register(BladeDirectivesServiceProvider::class);
    $app->boot();

    return [$app, $app->make(HttpKernel::class)];
}

/**
 * Renders one case's template and returns its fixture entry.
 *
 * @param array<string, mixed> $case
 * @return array<string, mixed>
 */
function render(Application $app, ?HttpKernel $http, array $case): array
{
    $template = $case['php'];
    $data = array_map(fixture_value(...), $case['data'] ?? []);
    if (isset($case['errors'])) {
        $bag = new ViewErrorBag;
        $bag->put('default', new MessageBag($case['errors']));
        $data['errors'] = $bag;
    }
    $result = null;
    $failure = null;
    $attempt = static function () use ($template, $data, &$result, &$failure): void {
        try {
            $result = Blade::render($template, $data);
        } catch (Throwable $error) {
            while ($error instanceof ViewException && $error->getPrevious() !== null) {
                $error = $error->getPrevious();
            }
            $failure = $error;
        }
    };

    if ($http === null) {
        $attempt();
    } elseif (isset($case['route'])) {
        $path = '/cases/' . $case['id'];
        $route = Route::get($path, $attempt);
        // `unnamed` gives the route no name; `route_name` is another name than the usual one.
        $name = ($case['unnamed'] ?? false) ? null : ($case['route_name'] ?? 'webshop.checkout');
        if ($name !== null) {
            $route->name($name);
        }
        app('router')->getRoutes()->refreshNameLookups();
        ob_start();
        $http->handle(Request::create('https://example.test' . $path))->send();
        ob_end_clean();
    } else {
        $attempt();
    }

    if ($failure !== null) {
        return ['error' => get_class($failure)];
    }

    return ['html' => $result];
}

/** @param mixed $value */
function fixture_value(mixed $value): mixed
{
    if (! is_array($value)) {
        return $value;
    }
    if (isset($value['$class'])) {
        return new $value['$class'];
    }

    return array_map(fixture_value(...), $value);
}

/**
 * Renders a case that may end the script in a child process.
 *
 * @param array<string, mixed> $case
 * @return array<string, mixed>
 */
function debug(array $case): array
{
    if (isset($case['route'])) {
        throw new InvalidArgumentException("debug case {$case['id']} can't render through a route");
    }

    $command = [PHP_BINARY, '-d', 'display_errors=stderr', __FILE__, '--debug-case', json_encode($case, JSON_THROW_ON_ERROR)];
    $process = proc_open($command, [1 => ['pipe', 'w'], 2 => ['pipe', 'w']], $pipes, dirname(PUBLIC_DIR));
    $stdout = stream_get_contents($pipes[1]);
    fclose($pipes[1]);
    fclose($pipes[2]);
    $exit = proc_close($process);
    restore_public();

    // VarDumper numbers its dumps and names the compiled view; neither is stable between runs.
    $stdout = (string) preg_replace('/sf-dump-[0-9a-f]+/i', 'sf-dump-ID', $stdout);
    $stdout = (string) preg_replace('@// [0-9a-f]{32}\.blade\.php@', '// <compiled>', $stdout);

    return ['stdout' => $stdout, 'exit' => $exit];
}

/** @param array<string, mixed> $settings */
function apply_public(array $settings): void
{
    $manifest = $settings['manifest'] ?? DEFAULT_MANIFEST;
    if ($manifest === false) {
        @unlink(PUBLIC_DIR . '/mix-manifest.json');
    } else {
        $json = is_string($manifest) ? $manifest : json_encode($manifest, JSON_UNESCAPED_SLASHES | JSON_THROW_ON_ERROR);
        file_put_contents(PUBLIC_DIR . '/mix-manifest.json', $json . "\n");
    }
    @unlink(PUBLIC_DIR . '/hot');
    if (isset($settings['hot'])) {
        file_put_contents(PUBLIC_DIR . '/hot', $settings['hot'] . "\n");
    }
    // Laravel's Mix class caches each manifest by its path: a case whose entries are its own
    // reads the manifest of the directory it names.
    foreach ($settings['manifests'] ?? [] as $directory => $entries) {
        if (basename($directory) !== $directory) {
            throw new InvalidArgumentException("manifests: {$directory} is not a plain name");
        }
        @mkdir(PUBLIC_DIR . '/' . $directory, 0755, true);
        file_put_contents(
            PUBLIC_DIR . "/{$directory}/mix-manifest.json",
            json_encode($entries, JSON_UNESCAPED_SLASHES | JSON_THROW_ON_ERROR) . "\n",
        );
    }
    config([
        'app.debug' => $settings['app_debug'] ?? false,
        'app.mix_url' => $settings['mix_url'] ?? '',
        'app.mix_hot_proxy_url' => $settings['mix_hot_proxy_url'] ?? '',
    ]);
}

function restore_public(): void
{
    foreach (glob(PUBLIC_DIR . '/*/mix-manifest.json') ?: [] as $file) {
        @unlink($file);
        @rmdir(dirname($file));
    }

    apply_public([]);
}

/** @param array<string, mixed> $fixture */
function encode(array $fixture): string
{
    return json_encode($fixture, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_THROW_ON_ERROR) . "\n";
}
