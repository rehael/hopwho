# hopwho

What is this address? Give it an IP address, a domain or a URL. It answers in one line who runs the thing and what it is used for, and shows the data behind that line.

![The window after a lookup of google.com: verdict, route and DNS records](docs/screenshot.png)

- `hopwho` – command line. One run, one plain-text report.
- `ghopwho` – window. The same report, a route trace that keeps counting like WinMTR, and a report on any hop you click.

## What you get

- **Verdict** – for an address: kind of network (mobile pool, access, hosting, cloud, CDN), holder, AS number, country. For a name: who runs its DNS, mail and web address, and the registrar.
- **DNS** – A, AAAA, CNAME chain, NS, SOA, MX, TXT, CAA, DS, and reverse names.
- **Origin** – announced prefix and AS, from Team Cymru.
- **Registration** – network and domain records over RDAP, whois as the fallback, legal text cut.
- **Route** (window) – loss and round-trip times per hop, with reverse name and origin network.

Not covered: TLS, SPF, DMARC, MTA-STS, geolocation.

## Install

```text
cargo binstall --git https://github.com/rehael/hopwho hopwho
cargo binstall --git https://github.com/rehael/hopwho ghopwho
```

Or take the Windows or Linux archive from the [releases](https://github.com/rehael/hopwho/releases). From source, which is the way on macOS: `cargo install --git https://github.com/rehael/hopwho hopwho ghopwho` (Rust 1.95 or newer).

## Use

```text
hopwho <input>                          IP address, domain or URL
hopwho -h | -v
ghopwho [--theme dark|light] [input]
```

`hopwho` exits with 0 when the target was found, 1 when the name does not exist, 2 on bad input.

In the window: pick the resolver (system, first DNS server of the adapter, Cloudflare, OpenDNS, Google), copy everything as text or Markdown, or select any text with the mouse. Enter looks up, Ctrl+L goes to the input, Esc closes the hop report.

`ghopwho` writes a commented `config.toml` on first start (`%APPDATA%\hopwho`, `~/Library/Application Support/hopwho` or `~/.config/hopwho`): start resolver, theme preset, single colours.

## Platforms

Windows is the main platform; the route trace needs no administrator rights there. On Linux and macOS the route trace is not available yet, the rest works. Releases are built for Windows and Linux.

## Licence

MIT. The fonts Inter and Fira Code are embedded under the SIL Open Font License, texts in `ghopwho/assets/fonts`.
