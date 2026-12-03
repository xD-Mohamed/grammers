# Dependencies

## grammers-crypto

Provides the obfuscation cipher for MTProxy and the cipher operations used by
the loopback test peers. Ordinary connections use the buffer exported by
`grammers-mtproto`.

## grammers-mtproto

Contains the actual implementation of the protocol without performing any IO. This crate's job
is to make use of said protocol over an actual network, and to coordinate sending messages.

## grammers-tl-types

Used to be able to execute certain protocol functions and to refer to the items produced by it.

## grammers-session

Update handling is very spread across Telegram's entire protocol.
Notable exceptions are types which aren't updates but affect them,
and partial updates that depend on the request that produced them.

Depending on the session means the bulk of that logic can remain separate.

## os_info

Telegram requires clients to send some basic system information when connecting to the server,
such as OS type or system version. If these values are not explicitly provided by the user, the
crate is used to load the expected values.

## locate-locale

Similar rationale to `os_info`, Telegram expects a system language code used by the client
(presumably for things such as localized service messages among others).

## tokio

Primarly used for its asynchronous `TcpStream`, although its channels are also used in order to
communicate with the sender.

## bytes

Used for input and output buffers.

## tracing

Used to log what's going on during the lifetime of the sender.

## tracing-subscriber

Used in the tests in order to debug with more information when things go wrong.

## toml

Used to test that this file lists all dependencies from `Cargo.toml`.

## url

Used to parse the optional proxy URL.

## hickory-resolver

Used to look up the IP address of the proxy host if a domain is provided.

## tokio-socks

SOCKS4 and SOCKS5 proxy handshakes, retaining the existing Tokio connector.

## base64

Optional proxy dependency for HTTP Basic authentication and MTProxy secret decoding.

## percent-encoding

Optional proxy dependency to decode URL user IDs and passwords without lossy conversion.

## httparse

Optional proxy dependency for bounded HTTP CONNECT response parsing. Reuses an
established parser without pulling an HTTP client/runtime into the sender.

## tokio-rustls

Optional HTTPS proxy dependency for asynchronous, certificate-verified TLS.
Uses the explicit ring provider without changing an application's global provider.

## webpki-roots

Bundled Mozilla trust roots for HTTPS proxy certificate verification. Optional;
no system trust-store loading or blocking filesystem work during connection setup.

## getrandom

Optional proxy dependency for fresh MTProxy nonces, padding and fake-TLS greetings.
The same secure entropy provider already used by grammers-crypto.

## hmac

Optional proxy dependency for fake-TLS HMAC-SHA256 and constant-time tag verification.
Reuses the RustCrypto dependency already used by grammers-crypto.

## rcgen

Development-only dependency generating synthetic local TLS certificates for proxy
tests. No test certificates/keys, real credentials or CA bypass enter production.

## socks5-server

Used to test for SOCKS5 proxy support.

## sha1

Used by the loopback measurement test's local responder to derive the auth key ID.

## sha2

Used by the loopback measurement test's local responder for MTProto 2.0 message keys.
With the optional proxy feature, also supplies SHA-256 for MTProxy fake-TLS authentication.

## flate2

Used by the loopback measurement test's local responder to gzip-pack replies.

## libc

Linux-only development dependency for the local loopback harness: per-thread
user/system CPU accounting with getrusage and reproducible CPU affinity.
It does not add a production runtime dependency.
