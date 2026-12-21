<?php
// locaDev's dump server. Written by locaDev; changes are overwritten.
// Receives dump() and dd() from sites (Symfony VarDumper's server protocol)
// on 127.0.0.1:9912 only, and appends each one as a JSON line to the file
// named by the first argument. locaDev's Dumps page reads that file.

use Symfony\Component\VarDumper\Cloner\Data;
use Symfony\Component\VarDumper\Dumper\HtmlDumper;
use Symfony\Component\VarDumper\Server\DumpServer;

require __DIR__ . '/vendor/autoload.php';

$out = $argv[1] ?? '';
if ($out === '') {
    fwrite(STDERR, "usage: php dump-server.php <dumps.jsonl>\n");
    exit(2);
}

$server = new DumpServer('tcp://127.0.0.1:9912');
$server->start();
fwrite(STDOUT, "Dump server listening on 127.0.0.1:9912\n");

$server->listen(function (Data $data, array $context, int $clientId) use ($out): void {
    // A fresh dumper each time, so each dump carries its own styles.
    $dumper = new HtmlDumper();
    $dumper->setDisplayOptions(['maxDepth' => 64, 'maxStringLength' => 4096]);
    // The page shows it in a frame that runs no scripts: drop VarDumper's.
    // Strings from the dump are escaped (&lt;script), so only its own go.
    $html = (string) preg_replace('#<script\b[^>]*>.*?</script>#is', '', (string) $dumper->dump($data, true));
    $source = $context['source'] ?? [];
    $request = $context['request'] ?? [];
    $line = json_encode([
        'time' => (float) ($context['timestamp'] ?? microtime(true)),
        'file' => (string) ($source['file'] ?? ''),
        'line' => (int) ($source['line'] ?? 0),
        'uri' => (string) ($request['uri'] ?? ''),
        'html' => $html,
    ], JSON_UNESCAPED_SLASHES | JSON_INVALID_UTF8_SUBSTITUTE);
    if ($line !== false) {
        file_put_contents($out, $line . "\n", FILE_APPEND | LOCK_EX);
    }
});
