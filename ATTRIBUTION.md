# Attribution

AIR BASE names and product marks are covered by LICENSE-BRAND. Third-party trademarks belong to their respective owners. See THIRD-PARTY-LICENSES.txt for dependencies.

The AIR BASE application icon at desktop/src-tauri/icons/icon.png is brand artwork.

## Desktop CAD viewer

The STEP importer uses [occt-import-js 0.0.23](https://www.npmjs.com/package/occt-import-js/v/0.0.23) (LGPL-2.1) and Open CASCADE Technology. Their license texts ship with the frontend. The original package, including the WebAssembly module, is pinned by integrity in frontend/package-lock.json. The [source](https://github.com/kovacsv/occt-import-js) and its linked OCCT sources retain their own terms. The JavaScript glue is modified at build time by frontend/vite.config.mjs for the desktop content security policy. To replace the library, install a compatible version in frontend, review that transformation, and rebuild using docs/desktop.md. The application license does not restrict modification or reverse engineering to debug these library changes.

The SDK theme includes AIR brand artwork governed by LICENSE-BRAND. See THIRD-PARTY-LICENSES.txt for the dependency inventory, including unmodified MPL crates and development tools such as [caniuse-lite](https://github.com/browserslist/caniuse-lite) (Can I use data, CC BY 4.0).
