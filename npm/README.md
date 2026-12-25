# FerusCAD on npm

`npm i -g feruscad` and `npx feruscad` run the same programs as the archives of a release. Nothing is built or downloaded by a script at the install,
so `--ignore-scripts`, `npx`, `pnpm dlx` and `bunx` work.

| Package | Has |
| --- | --- |
| [feruscad](packages/feruscad) | a short script that starts the program of the package for this system. It has no dependencies but the optional ones below |
| `@feruscad/linux-x64`, `@feruscad/linux-arm64` | the program for Linux. It has the C library inside, so it runs with glibc and with musl, and the package names no `libc` |
| `@feruscad/darwin-arm64`, `@feruscad/darwin-x64` | the program for macOS |
| `@feruscad/win32-x64` | the program for Windows |

npm reads `os` and `cpu` in each of the five and installs the one that fits. The archives call the same systems `macos-arm64`, `macos-x64` and `windows-x64`.

## Commands

`scripts/npm.mjs` needs Node 18 or newer and nothing else. Run it at the root of the repository:

| Command | Does |
| --- | --- |
| `node npm/scripts/npm.mjs version 0.2.0` | gives this version to all crates, what they ask of each other, the lock files and the packages |
| `node npm/scripts/npm.mjs check-versions v0.2.0` | fails unless all of them have the same version, and that of the tag if there is one |
| `node npm/scripts/npm.mjs stage linux-x64 FOLDER` | copies the program in `FOLDER` and its licences into the package. The system can also have its name of the archives or of Rust |
| `node npm/scripts/npm.mjs smoke` | packs `feruscad` and the package for this system, installs them from a registry of its own, and runs them in each way that a user does |
| `node npm/scripts/npm.mjs prepare v0.2.0` | downloads the archives of a release that is out, compares their checksums, and stages all five |
| `node npm/scripts/npm.mjs publish` | publishes the five and then `feruscad`, without those that npm has already. `--dry-run` only tries it |

A version such as `0.2.0-rc.1` gets the tag `next`, so `npm i -g feruscad` never takes it.

To try a program that you just built:

```sh
(cd rust && cargo build --release --locked -p feruscad-cli)
node npm/scripts/npm.mjs stage linux-x64 rust/target/release
node npm/scripts/npm.mjs smoke
node --test npm/scripts/npm.test.mjs
```

## Publishing

The job `publish-npm` in `.github/workflows/release.yml` runs when a person publishes the draft of a release. npm trusts that workflow, so there is no
token. If the job stops halfway, run it again.

### The first version

npm only trusts a workflow for a package that it has. So the first version goes there by hand, from the tag of a release that is out:

1. Make the organization `feruscad` on npm, which the names `@feruscad/...` need
2. `npm login`, then `node npm/scripts/npm.mjs prepare v0.1.0` and `node npm/scripts/npm.mjs publish`
3. Tell npm about the workflow for each of the six packages, on its page under Settings, or with npm 11.15 or newer:

   ```sh
   npm trust github feruscad --file release.yml --repo praveenperera/feruscad --env npm --allow-publish
   ```

   The workflow has to be allowed to publish. npm forgets this again if nothing is published within two days, so do it shortly before the next release
4. After that release, forbid tokens on the same page. Then only the workflow can publish
