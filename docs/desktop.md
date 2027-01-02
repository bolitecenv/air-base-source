# Desktop, CLI and local MCP

Start with a new folder or an existing worktree. Registering creates a local `.airbase/project.json`. Paths in the manifest are relative. Keep the file with the project if you want to share its structure. The local catalog stores worktree registrations separately. Opening the app does not upload a project.

## macOS build

Use Xcode command line tools, stable Rust, Node.js 22 and Git. Run from the checkout root.

```sh
make sdk-init
cargo build --locked --release --manifest-path core/Cargo.toml
npm ci --prefix frontend
(cd desktop && npx --yes @tauri-apps/cli@2.13.1 build --bundles app -- --locked)
```

The bundle is at `desktop/src-tauri/target/release/bundle/macos/AIR BASE.app`. A local build has no Developer ID notarization. See [release checks](release.md).

## Local workflow

Run `core/target/release/airbase scan /path/to/project` to inspect files before registering. Use `register` with the same folder and then `status` or `bom`. The [sample](../examples/robot.project.json) illustrates references only. Its CAD files and firmware are fictional.

For a single-folder MCP client use the CLI executable with arguments `["mcp", "/absolute/project/folder"]`. For multiple registered worktrees use `["mcp", "--catalog"]`. With the app executable inside Contents/MacOS use `--mcp` in place of `mcp`. Select a worktree via airbase_projects and its project_key. Read-only access may expose filenames and design data to the client.

AIR EDA, SolidCraft and the virtual board are optional local integrations. Configure only trusted executables. Use AIR_BASE_HUB_URL for an optional sharing site. AIR_DEV_MCP_URL enables device discovery. Preview airbase_dev_discovery first; confirmation sends the normalized device ID. No external service is needed for local inspection.

## Working on the desktop

This checkout is the source of the desktop, CLI and bundled MCP. Submit changes here. There is no private source export step. Update the sdk gitlink only after its commit is available in the public SDK repository. Run make test on a clean clone.

The design review joins the board, CAD and BOM via air-design.json. The publication panel prepares read-only exports, lets you select files for GitHub, and can create a private HUB draft. GitHub writes may make the selected files public immediately. Inspect the destination and licenses before approving. HUB publication remains separate.

Under MCP integration you can optionally grant seven public lookup operations to Codex or Antigravity CLI. This also installs a user-wide public-design lookup instruction. Review the preview before confirming. Revoke it in the same panel before switching server URLs. This does not grant shell execution, publishing or administrative access.
