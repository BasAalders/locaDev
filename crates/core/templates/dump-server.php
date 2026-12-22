<?php
// locaDev's dump server. Written by locaDev; changes are overwritten.
// Receives dump() and dd() from sites (Symfony VarDumper's server protocol)
// on 127.0.0.1:9912 only, and appends each one as a JSON line to the file
// named by the first argument. locaDev's Dumps page reads that file.
//
// An own loop instead of VarDumper's DumpServer::listen(): any web page can
// POST to 127.0.0.1:9912, so a client that speaks HTTP or sends a header
// line is dropped, each line is capped, and the file stops growing at 20 MB.

use Symfony\Component\VarDumper\Cloner\Data;
use Symfony\Component\VarDumper\Cloner\Stub;
use Symfony\Component\VarDumper\Dumper\HtmlDumper;

require __DIR__ . '/vendor/autoload.php';

const MAX_LINE = 8 << 20;
const MAX_FILE = 20 << 20;

$out = $argv[1] ?? '';
if ($out === '') {
    fwrite(STDERR, "usage: php dump-server.php <dumps.jsonl>\n");
    exit(2);
}

$server = @stream_socket_server('tcp://127.0.0.1:9912', $errno, $errstr);
if ($server === false) {
    fwrite(STDERR, "Server start failed on 127.0.0.1:9912: $errstr $errno\n");
    exit(1);
}
fwrite(STDOUT, "Dump server listening on 127.0.0.1:9912\n");

/** Whether a line is one VarDumper payload: base64, ended by a newline. */
function is_payload(string $line): bool
{
    if (!str_ends_with($line, "\n")) {
        return false; // cut at MAX_LINE, or the client went away mid-line
    }
    if (preg_match('#^[A-Z]+ \S+ HTTP/#', $line) || preg_match('#^[A-Za-z0-9-]+:#', $line)) {
        return false; // an HTTP request line or a header
    }
    return (bool) preg_match('#^[A-Za-z0-9+/]+={0,2}\r?\n$#', $line);
}

function write_dump(string $out, Data $data, array $context): void
{
    clearstatcache(true, $out);
    if (@filesize($out) > MAX_FILE) {
        return;
    }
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
}

$clients = [];
while (true) {
    $read = $clients;
    $read[] = $server;
    $none = [];
    if (@stream_select($read, $none, $none, null) === false) {
        continue;
    }
    foreach ($read as $s) {
        if ($s === $server) {
            $c = @stream_socket_accept($server, 0);
            if ($c !== false) {
                // A client that stops mid-line can't hold the server for long.
                stream_set_timeout($c, 5);
                $clients[(int) $c] = $c;
            }
            continue;
        }
        $line = fgets($s, MAX_LINE);
        if ($line === false || !is_payload($line)) {
            unset($clients[(int) $s]);
            fclose($s);
            continue;
        }
        // Exactly as VarDumper's own server decodes it.
        $payload = @unserialize(base64_decode($line), ['allowed_classes' => [Data::class, Stub::class]]);
        if (!is_array($payload) || count($payload) < 2 || !$payload[0] instanceof Data || !is_array($payload[1])) {
            continue;
        }
        write_dump($out, $payload[0], $payload[1]);
    }
}
