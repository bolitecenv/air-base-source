# macOS release checklist

1. Match the version in core, the desktop crate, Tauri config and frontend manifests. Check the pinned SDK commit and clean-clone results.
2. Run the Desktop workflow on main. Inspect the CLI and app MCP handshake, binary architecture, source revision, licenses and checksums. CI artifacts are development builds.
3. Before distributing binaries, collect required third-party notices and source offers, sign with the publisher's Developer ID, notarize, staple and verify with codesign and spctl on a clean Mac. Rebuild checksums after signing. Never put a signing identity in this repository.
4. Create a draft release with a reviewed tag, signed ZIP, CLI, applicable notices, SHA256SUMS, release notes and migration guidance. Test the downloaded files before publishing.
