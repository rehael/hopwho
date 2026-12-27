# hopwho

Answers "what is this address" as simply as possible, for an IP address, a domain or a URL. Public at `github.com/rehael/hopwho`, MIT.

## Shape

- `core` (`hopwho-core`) – the engine: target parsing, DNS, origin lookup, RDAP and whois, verdict, report, route trace. No async runtime: threads and blocking sockets.
- `hopwho` – the command line: `hopwho [-h|-v|input]`. One run, plain text, no route.
- `ghopwho` – the window: eframe with the glow backend, controls painted by hand, egui widgets only for the input field and for selectable text.

## Decisions

- The verdict line is the product. Everything below it is the evidence.
- A hop is looked up in full only on demand, one hop per click. The route itself resolves only the reverse name and the origin network of each hop.
- Resolver choices: system, first DNS server of the adapter, Cloudflare, OpenDNS, Google.
- Out of scope: TLS, SPF, DMARC, MTA-STS, geolocation.
- No publication on crates.io (`publish = false`). Releases are GitHub releases, installed with `cargo binstall --git`.
- Windows is the main platform. Linux must build and run; the route trace is Windows only so far and says so.
- CI builds and releases Windows and Linux. macOS left the matrix on 2026-12-28: hosted arm64 runners did not pick the job up and the release waits for every build. The code built there once and is not checked since.
- The route trace uses the Windows ICMP interface (`IcmpSendEcho`, `Icmp6SendEcho2`), which needs no administrator rights. `trippy-core` was ruled out because it needs them.
- DNS goes over `hickory-proto` for the wire format and plain sockets, plus `DnsQuery_W` for the system resolver.
- The window paints its controls by hand on eframe: an approach rebuilt here from the idea, with no code taken from elsewhere.
- The light preset is derived from the dark one in OKHSL (`ghopwho/src/theme.rs`): tones get the lightness turned around, signal colours are lifted by 0.10 above that, the selection colour becomes a light tint. Change the dark preset or the rules, not the light values.
- Fira Code ligatures are switched off by hiding the font's GSUB table (`without_ligatures`), because `www` and `::` must read as typed.
- The settings file is written from a template with comments and never rewritten by the program.

## Working here

- Live network checks are valid only on an unfiltered network: a proxy that rewrites DNS answers or closes port 43 changes the results.
- Checks before a handoff: `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
- `cargo run -p hopwho-core --example trace -- <ip> [seconds]` runs the trace engine without the window.
- Tables that classify networks (`core/src/verdict.rs`) grow by cases: add the case as a test first.
- New source files stay under about 500 lines. `core/src/rdap.rs` and `ghopwho/src/app.rs` are close to it: split before adding.
