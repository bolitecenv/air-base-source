# Testing

Run `make test` at the root of a fresh Git checkout with Docker running. This initializes the pinned public SDK and runs Rust core, manifest and MCP tests, the frontend build and SDK link tests in disposable containers. No real design files or credentials are needed. Native macOS packaging and the bundled stdio smoke test run separately in GitHub Actions.
