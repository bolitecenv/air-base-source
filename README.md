# AIR BASE

Local-first product data management for hardware and software projects.

[日本語](README.ja.md) · [Getting started](docs/desktop.md) · [Releases](https://github.com/bolitecenv/air-base-source/releases) · [AIR SDK](https://github.com/bolitecenv/air-sdk)

Track design dependencies, compare files against a reviewed baseline, inspect a bill of materials, and connect CAD, electronics and simulation tools from one workspace. The CLI and macOS app provide a read-only MCP interface. Local project management requires no account, database server or subscription.

## Try the source

Install Git and Docker with the daemon running. The first build downloads public dependencies.

```sh
git clone https://github.com/bolitecenv/air-base-source.git
cd air-base-source
make test
```

The SDK is pinned as a submodule. [Build the macOS application](docs/desktop.md) or inspect the [synthetic robot project](examples/robot.project.json). Desktop packaging targets Apple Silicon. Third-party product integrations require the corresponding software.

A project stays on your computer until you choose to share it. Review repository URLs and any metadata before sharing. Protect your MCP client as you would a local user with read access to those files.

[Testing](TESTING.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [MIT OR Apache-2.0](LICENSE)
