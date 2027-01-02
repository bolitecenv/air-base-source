# macOS release checklist

1. Match the version in core, the desktop crate, Tauri config and frontend manifests. Check the pinned SDK commit and clean-clone results.
2. Run the Desktop workflow on main. Inspect the CLI and app MCP handshake, binary architecture, source revision, licenses and checksums. CI artifacts are development builds.
3. Before distributing binaries, collect required third-party notices and source offers, sign with the publisher's Developer ID, notarize, staple and verify with codesign and spctl on a clean Mac. Rebuild checksums after signing. Never put a signing identity in this repository.
4. Create a draft release with a reviewed tag, signed ZIP, CLI, applicable notices, SHA256SUMS, release notes and migration guidance. Test the downloaded files before publishing.

## Source review

Develop the PDM directly in this checkout. Do not export or import another repository's history.
Run `make test` and `./scripts/audit-source.sh` on a clean tree before pushing.
The audit checks the two committed trees. Review the complete outgoing commit range separately, including deleted paths and binary assets.
Keep private project fixtures and local release credentials outside both repositories.
Review the SDK gitlink, dependency inventory, notices and the CAD viewer terms in [ATTRIBUTION.md](../ATTRIBUTION.md) whenever dependencies change.
